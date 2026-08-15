#!/usr/bin/env python3
"""Low-overhead in-situ CPU incident recorder for PHASE-P002.

The recorder is external to moo-tui/moo-daemon, so CPU detection and snapshot
writes cannot perturb the application hot path. It keeps bounded samples in
memory and writes a snapshot only after one process exceeds the threshold for
consecutive samples.
"""
from __future__ import annotations

import argparse
import collections
import hashlib
import os
import pathlib
import platform
import re
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass
from datetime import datetime, timezone

HZ = os.sysconf("SC_CLK_TCK")
CPU_COUNT = os.cpu_count() or 1
SAMPLE_LIMIT = 120
TRANSITION_LIMIT = 512
SECRET_RE = re.compile(r"(token|secret|password|passwd|credential|api[_-]?key|access[_-]?key)", re.I)


@dataclass
class ProcSample:
    timestamp: float
    pid: int
    cpu: float
    threads: list[tuple[int, str, float]]


def read_stat(pid: int) -> tuple[int, int, int, str, int, int] | None:
    try:
        text = pathlib.Path(f"/proc/{pid}/stat").read_text()
        end = text.rfind(")")
        fields = text[end + 2 :].split()
        # fields[0] is state (field 3); utime is field 14 and stime 15.
        return pid, int(fields[11]), int(fields[12]), fields[0], int(fields[1]), int(fields[19])
    except (FileNotFoundError, ProcessLookupError, ValueError, IndexError):
        return None


def thread_stats(pid: int) -> list[tuple[int, str, int]]:
    result: list[tuple[int, str, int]] = []
    task_dir = pathlib.Path(f"/proc/{pid}/task")
    try:
        tids = list(task_dir.iterdir())
    except FileNotFoundError:
        return result
    for entry in tids:
        stat = read_stat(int(entry.name))
        if stat is None:
            continue
        try:
            name = (entry / "comm").read_text().strip()
        except FileNotFoundError:
            name = "?"
        result.append((stat[0], name, stat[1] + stat[2]))
    return result


def proc_identity(pid: int) -> dict[str, str]:
    values: dict[str, str] = {"pid": str(pid)}
    for key, path in (("exe", f"/proc/{pid}/exe"), ("cwd", f"/proc/{pid}/cwd")):
        try:
            values[key] = os.path.realpath(path)
        except OSError:
            values[key] = "unavailable"
    try:
        values["cmdline"] = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes().replace(b"\0", b" ").decode(errors="replace").strip()
    except FileNotFoundError:
        values["cmdline"] = "unavailable"
    try:
        values["parent_pid"] = str(read_stat(pid)[4]) if read_stat(pid) else "unavailable"
    except (IndexError, TypeError):
        values["parent_pid"] = "unavailable"
    exe = values.get("exe", "")
    if exe and os.path.isfile(exe):
        digest = hashlib.sha256(pathlib.Path(exe).read_bytes()).hexdigest()
        values["sha256"] = digest
        values["mtime"] = str(pathlib.Path(exe).stat().st_mtime_ns)
    return values


def safe_env(pid: int) -> dict[str, str]:
    try:
        raw = pathlib.Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
    except FileNotFoundError:
        raw = []
    result = {}
    for item in raw:
        if b"=" not in item:
            continue
        key, value = item.split(b"=", 1)
        name = key.decode(errors="replace")
        if not (name.startswith(("MOO_", "TERM", "COLORTERM", "KITTY", "TMUX", "STY", "SSH_"))):
            continue
        result[name] = "<redacted>" if SECRET_RE.search(name) else value.decode(errors="replace")
    return result


def write_fingerprint(path: pathlib.Path, pids: list[int]) -> None:
    root = pathlib.Path(__file__).resolve().parents[1]
    lines = [f"capture_utc={datetime.now(timezone.utc).isoformat()}", f"hostname={platform.node()}", f"kernel={platform.release()}", f"cpu_model={platform.processor()}", f"logical_cpus={CPU_COUNT}", f"python={platform.python_version()}"]
    try:
        lines.append(f"git_commit={subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip()}")
    except subprocess.SubprocessError:
        lines.append("git_commit=unavailable")
    for pid in pids:
        ident = proc_identity(pid)
        lines.append(f"process_{pid}=" + ";".join(f"{k}={v}" for k, v in sorted(ident.items())))
        env = safe_env(pid)
        lines.extend(f"process_{pid}_env_{k}={v}" for k, v in sorted(env.items()))
    lines.extend(f"host_env_{k}={('<redacted>' if SECRET_RE.search(k) else v)}" for k, v in sorted(os.environ.items()) if k.startswith(("MOO_", "TERM", "COLORTERM", "KITTY", "TMUX", "STY", "SSH_")) and not SECRET_RE.search(k))
    lines.append(f"profile={'debug' if any('/debug/' in proc_identity(pid).get('exe', '') for pid in pids) else 'unknown'}")
    lines.append(f"graphics_protocol={'kitty-capable' if os.environ.get('KITTY_WINDOW_ID') else 'unknown'}")
    config = os.environ.get("MOO_CONFIG_PATH", str(root / "config" / "moo.toml"))
    lines.append(f"config_path={config}")
    try:
        lines.append(f"config_sha256={hashlib.sha256(pathlib.Path(config).read_bytes()).hexdigest()}")
    except OSError:
        lines.append("config_sha256=unavailable")
    path.write_text("\n".join(lines) + "\n")


def sample_process(pid: int, previous: dict[int, tuple[int, float]], now: float) -> ProcSample | None:
    root = read_stat(pid)
    if root is None:
        return None
    total = root[1] + root[2]
    old_total, old_at = previous.get(pid, (total, now))
    previous[pid] = (total, now)
    elapsed = max(now - old_at, 1e-6)
    cpu = (total - old_total) / HZ / elapsed * 100.0
    threads = []
    for tid, name, ticks in thread_stats(pid):
        key = (pid << 32) | tid
        old_ticks, old_thread_at = previous.get(key, (ticks, now))
        previous[key] = (ticks, now)
        threads.append((tid, name, (ticks - old_ticks) / HZ / max(now - old_thread_at, 1e-6) * 100.0))
    return ProcSample(now, pid, max(cpu, 0.0), threads)


def write_lines(path: pathlib.Path, lines: list[str]) -> None:
    path.write_text("\n".join(lines) + ("\n" if lines else ""))


def snapshot(out: pathlib.Path, pids: list[int], samples: collections.deque[ProcSample], transitions: collections.deque[str], trigger: str) -> None:
    out.mkdir(parents=True, exist_ok=True)
    write_fingerprint(out / "runtime-fingerprint.txt", pids)
    write_lines(out / "process-cpu.txt", [f"{s.timestamp:.3f} pid={s.pid} cpu={s.cpu:.2f}" for s in samples])
    write_lines(out / "thread-cpu.txt", [f"{s.timestamp:.3f} pid={s.pid} tid={tid} name={name} cpu={cpu:.2f}" for s in samples for tid, name, cpu in s.threads])
    write_lines(out / "perf1s-before-after.txt", [f"trigger={trigger}"] + [f"{s.timestamp:.3f} pid={s.pid} cpu={s.cpu:.2f} threads={len(s.threads)}" for s in samples])
    write_lines(out / "state-transitions.txt", list(transitions))
    write_lines(out / "lifecycle.txt", [x for x in transitions if "live" in x.lower() or "ipc" in x.lower() or "membership" in x.lower()])
    write_lines(out / "graphics.txt", [x for x in transitions if "graphic" in x.lower() or "render" in x.lower()])
    write_lines(out / "event-loop.txt", [x for x in transitions if "loop" in x.lower() or "event" in x.lower() or "draw" in x.lower()])
    write_lines(out / "rs.txt", [x for x in transitions if "rs" in x.lower() or "batch" in x.lower()])
    write_lines(out / "daemon.txt", [f"{s.timestamp:.3f} pid={s.pid} cpu={s.cpu:.2f}" for s in samples if s.pid != min(pids)])
    for pid in pids:
        try:
            shutil.copyfile(f"/proc/{pid}/maps", out / f"maps-{pid}.txt")
            shutil.copyfile(f"/proc/{pid}/status", out / f"threads-{pid}.txt")
        except OSError:
            pass
    hot = max((max(s.threads, key=lambda x: x[2]) for s in samples if s.threads), key=lambda x: x[2], default=None)
    if hot:
        write_lines(out / "hot-thread.txt", [f"tid={hot[0]} name={hot[1]} cpu={hot[2]:.2f}"])


def self_test() -> int:
    ring = collections.deque(maxlen=SAMPLE_LIMIT)
    for i in range(SAMPLE_LIMIT + 10):
        ring.append(i)
    assert len(ring) == SAMPLE_LIMIT and ring[0] == 10
    assert SECRET_RE.search("MOO_API_TOKEN")
    assert not SECRET_RE.search("MOO_IPC_SOCKET_PATH")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tui-pid", type=int, required=False)
    parser.add_argument("--daemon-pid", type=int, required=False)
    parser.add_argument("--output", default="artifacts/P002/incidents")
    parser.add_argument("--duration", type=float, default=300)
    parser.add_argument("--threshold", type=float, default=80.0)
    parser.add_argument("--trigger-samples", type=int, default=2)
    parser.add_argument("--sample-interval", type=float, default=1.0)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if os.environ.get("MOO_CPU_INCIDENT_CAPTURE") != "1":
        print("set MOO_CPU_INCIDENT_CAPTURE=1 to arm the recorder", file=sys.stderr)
        return 2
    pids = [p for p in (args.tui_pid, args.daemon_pid) if p]
    if not pids:
        parser.error("at least one of --tui-pid or --daemon-pid is required")
    samples: collections.deque[ProcSample] = collections.deque(maxlen=SAMPLE_LIMIT)
    transitions: collections.deque[str] = collections.deque(maxlen=TRANSITION_LIMIT)
    previous: dict[int, tuple[int, float]] = {}
    hot_count: dict[int, int] = collections.defaultdict(int)
    triggered = False
    trigger_time = 0.0
    snapshot_dir: pathlib.Path | None = None
    started = time.monotonic()
    while time.monotonic() - started < args.duration:
        now = time.time()
        for pid in pids:
            sample = sample_process(pid, previous, now)
            if sample is None:
                continue
            samples.append(sample)
            hot = max((x[2] for x in sample.threads), default=0.0)
            transitions.append(f"{now:.3f} sample pid={pid} process_cpu={sample.cpu:.2f} hottest_thread_cpu={hot:.2f}")
            if sample.cpu >= args.threshold:
                hot_count[pid] += 1
            else:
                hot_count[pid] = 0
            if not triggered and hot_count[pid] >= args.trigger_samples:
                triggered = True
                trigger_time = time.monotonic()
                snapshot_dir = pathlib.Path(args.output) / datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
                snapshot(snapshot_dir, pids, samples, transitions, f"pid={pid} cpu={sample.cpu:.2f}")
                sampler = pathlib.Path(__file__).with_name("gdb_sample_profile.py")
                if sampler.exists():
                    with (snapshot_dir / "stack-samples.txt").open("w") as stack:
                        subprocess.Popen([sys.executable, str(sampler), str(pid), "--duration", "8", "--interval", ".1", "--output", str(snapshot_dir / "stack-samples.raw.txt")], stdout=stack, stderr=subprocess.STDOUT)
        if triggered and snapshot_dir and time.monotonic() - trigger_time >= 30:
            snapshot(snapshot_dir, pids, samples, transitions, "post-trigger-update")
            triggered = False
        time.sleep(args.sample_interval)
    if snapshot_dir:
        snapshot(snapshot_dir, pids, samples, transitions, "final")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
