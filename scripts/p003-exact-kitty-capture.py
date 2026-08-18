#!/usr/bin/env python3
"""Capture a TUI startup from child creation on the current real terminal.

This is deliberately an external observer.  The child inherits stdin/stdout so
Kitty, crossterm, and ratatui-image see the same terminal as a normal launch.
Only stderr is redirected when tracing is enabled.  Sampling uses /proc and is
kept in memory until the child exits, so no file I/O is added to the hot path.

Examples (run in the Kitty window where the issue is visible):
  scripts/p003-exact-kitty-capture.py -- --socket /tmp/moo-dev.sock
  scripts/p003-exact-kitty-capture.py --output artifacts/P003/direct-kitty/run-01 -- \
      target/debug/moo-tui --socket /tmp/moo-dev.sock
"""
from __future__ import annotations

import argparse
import csv
import fcntl
import hashlib
import json
import os
import pathlib
import platform
import re
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time
from datetime import datetime, timezone

HZ = os.sysconf("SC_CLK_TCK")
SECRET = re.compile(r"(token|secret|password|passwd|credential|api[_-]?key|access[_-]?key)", re.I)
PREFIXES = ("MOO_", "RUST_LOG", "TERM", "COLORTERM", "KITTY", "TMUX", "STY", "SSH_")


def stat_fields(pid: int) -> list[str] | None:
    try:
        text = pathlib.Path(f"/proc/{pid}/stat").read_text()
        end = text.rfind(")")
        return text[end + 2 :].split()
    except (FileNotFoundError, ProcessLookupError, PermissionError):
        return None


def proc_stat(pid: int) -> dict[str, int | str] | None:
    fields = stat_fields(pid)
    if fields is None or len(fields) < 20:
        return None
    # fields begins at stat field 3 (state).
    try:
        return {
            "state": fields[0],
            "ppid": int(fields[1]),
            "utime": int(fields[11]),
            "stime": int(fields[12]),
            "threads": int(fields[17]),
            "starttime_ticks": int(fields[19]),
        }
    except ValueError:
        return None


def read_status(pid: int) -> dict[str, int]:
    result: dict[str, int] = {}
    try:
        lines = pathlib.Path(f"/proc/{pid}/status").read_text().splitlines()
    except (FileNotFoundError, PermissionError):
        return result
    for line in lines:
        key, _, value = line.partition(":")
        if key in {"VmRSS", "VmSize", "voluntary_ctxt_switches", "nonvoluntary_ctxt_switches", "Threads"}:
            try:
                result[key] = int(value.strip().split()[0])
            except (ValueError, IndexError):
                pass
    return result


def read_io(pid: int) -> dict[str, int]:
    result: dict[str, int] = {}
    try:
        lines = pathlib.Path(f"/proc/{pid}/io").read_text().splitlines()
    except (FileNotFoundError, PermissionError):
        return result
    for line in lines:
        key, _, value = line.partition(":")
        if key in {"read_bytes", "write_bytes", "syscr", "syscw"}:
            try:
                result[key] = int(value.strip())
            except ValueError:
                pass
    return result


def thread_rows(pid: int) -> list[dict[str, int | str]]:
    result: list[dict[str, int | str]] = []
    try:
        entries = list(pathlib.Path(f"/proc/{pid}/task").iterdir())
    except (FileNotFoundError, PermissionError):
        return result
    for entry in entries:
        try:
            tid = int(entry.name)
        except ValueError:
            continue
        stat = proc_stat(tid)
        if stat is None:
            continue
        try:
            name = (entry / "comm").read_text().strip()
        except (FileNotFoundError, PermissionError):
            name = "?"
        result.append({"tid": tid, "name": name, "utime": stat["utime"], "stime": stat["stime"]})
    return result


def sha256(path: str) -> str:
    try:
        digest = hashlib.sha256()
        with open(path, "rb") as stream:
            for block in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(block)
        return digest.hexdigest()
    except (OSError, TypeError):
        return "unavailable"


def safe_environment(env: dict[str, str]) -> dict[str, str]:
    return {
        key: ("<redacted>" if SECRET.search(key) else value)
        for key, value in sorted(env.items())
        if key.startswith(PREFIXES)
    }


def terminal_geometry() -> dict[str, object]:
    result: dict[str, object] = {}
    fd: int | None = None
    for candidate in (sys.stdout.fileno(), sys.stdin.fileno()):
        try:
            if os.isatty(candidate):
                fd = candidate
                break
        except OSError:
            pass
    try:
        result["tty"] = os.ttyname(fd if fd is not None else sys.stdout.fileno())
    except OSError:
        result["tty"] = "unavailable"
    try:
        size = shutil.get_terminal_size()
        result["cols"] = size.columns
        result["rows"] = size.lines
    except OSError:
        result["cols"] = result["rows"] = "unavailable"
    # TIOCGWINSZ is a read-only ioctl: it obtains cell and pixel dimensions
    # without sending a query or disturbing the interactive screen.
    if fd is not None:
        try:
            rows, cols, pixel_rows, pixel_cols = struct.unpack(
                "HHHH", fcntl.ioctl(fd, termios.TIOCGWINSZ, b"\\0" * 8)
            )
            result["ioctl_rows"] = rows
            result["ioctl_cols"] = cols
            result["pixel_width"] = pixel_cols or "unavailable"
            result["pixel_height"] = pixel_rows or "unavailable"
        except (OSError, struct.error):
            result["pixel_width"] = result["pixel_height"] = "unavailable"
    else:
        result["pixel_width"] = result["pixel_height"] = "unavailable"
    if os.environ.get("KITTY_WINDOW_ID") and shutil.which("kitty"):
        try:
            result["kitty_ls"] = subprocess.run(
                ["kitty", "@", "ls", "--match", f"id={os.environ['KITTY_WINDOW_ID']}"],
                text=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                timeout=1, check=False,
            ).stdout.strip()
        except (OSError, subprocess.TimeoutExpired):
            result["kitty_ls"] = "unavailable"
    return result


def identity(pid: int) -> dict[str, object]:
    exe = os.path.realpath(f"/proc/{pid}/exe")
    command = "unavailable"
    try:
        command = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes().replace(b"\0", b" ").decode(errors="replace").strip()
    except (FileNotFoundError, PermissionError):
        pass
    stat = proc_stat(pid) or {}
    return {
        "pid": pid,
        "exe": exe,
        "sha256": sha256(exe),
        "cmdline": command,
        "cwd": os.path.realpath(f"/proc/{pid}/cwd"),
        "parent_pid": stat.get("ppid", "unavailable"),
        "starttime_ticks": stat.get("starttime_ticks", "unavailable"),
    }


def git_info(root: pathlib.Path) -> dict[str, str]:
    def run(*args: str) -> str:
        try:
            return subprocess.check_output(args, cwd=root, text=True, stderr=subprocess.DEVNULL).strip()
        except (OSError, subprocess.CalledProcessError):
            return "unavailable"
    return {"commit": run("git", "rev-parse", "HEAD"), "status": run("git", "status", "--short")}


def write_json(path: pathlib.Path, value: object) -> None:
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--output", default="artifacts/P003/direct-kitty/run-unknown")
    parser.add_argument("--duration", type=float, default=300.0, help="stop after this many seconds (0 means until exit)")
    parser.add_argument("--interval", type=float, default=0.025, help="initial sample interval; fixed <=50ms for first 10s")
    parser.add_argument("--later-interval", type=float, default=0.25)
    parser.add_argument("--trace", action="store_true", help="enable semantic and terminal diagnostics")
    parser.add_argument("--daemon-pid", type=int, help="optional already-running daemon PID to fingerprint")
    parser.add_argument("command", nargs=argparse.REMAINDER, help="command after --")
    args = parser.parse_args()
    command = args.command[1:] if args.command and args.command[0] == "--" else args.command
    root = pathlib.Path(__file__).resolve().parents[1]
    default_command = [str(root / "target/debug/moo-tui"), "--socket", os.environ.get("MOO_IPC_SOCKET_PATH", "/tmp/moo.sock")]
    if not command:
        command = default_command
    elif command[0].startswith("-"):
        # `-- --socket ...` means use the default production binary with
        # additional TUI arguments, which keeps the user command short.
        command = [default_command[0], *command]
    executable = os.path.realpath(command[0])
    if not os.path.isfile(executable) or not os.access(executable, os.X_OK):
        parser.error(f"executable is not runnable: {executable}")

    out = pathlib.Path(args.output).resolve()
    out.mkdir(parents=True, exist_ok=True)
    started_wall = datetime.now(timezone.utc).isoformat()
    started = time.monotonic()
    env = os.environ.copy()
    trace_log = out / "tui-stderr.log"
    if args.trace:
        env.update({"MOO_TUI_STARTUP_TRACE": "1", "MOO_TIMELINE_REFRESH_TRACE": "1", "MOO_STDOUT_TRACE": "1", "MOO_TRACE_LOG": str(trace_log)})

    git = git_info(root)
    input_trace_enabled = env.get("MOO_INPUT_TRACE") == "1"
    rust_log = env.get("RUST_LOG", "")
    metadata: dict[str, object] = {
        "capture_utc": started_wall,
        "launcher": str(pathlib.Path(__file__).resolve()),
        "cwd": os.getcwd(),
        "command": command,
        "child_executable": executable,
        "child_sha256_before_exec": sha256(executable),
        "git": git,
        "python": sys.version,
        "kernel": platform.release(),
        "hostname": platform.node(),
        "cpu_model": platform.processor(),
        "logical_cpus": os.cpu_count(),
        "clock_ticks_per_second": HZ,
        "rustc": subprocess.run(["rustc", "-Vv"], text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False).stdout if shutil.which("rustc") else "unavailable",
        "environment": safe_environment(env),
        "effective_tracing": {
            "rust_log": rust_log,
            "moo_input_trace": env.get("MOO_INPUT_TRACE", ""),
            "tui_input_trace_enabled": input_trace_enabled and "tui_input_trace=info" in rust_log,
            "rs_benchmark_transaction_enabled": input_trace_enabled and "rs_benchmark_transaction=info" in rust_log,
            "directives": [
                "tui_input_trace=info",
                "rs_benchmark_transaction=info",
            ] if input_trace_enabled else [],
        },
        "terminal": terminal_geometry(),
        "profile": "debug" if "/debug/" in executable else ("release" if "/release/" in executable else "unknown"),
        "daemon_identity": identity(args.daemon_pid) if args.daemon_pid else "not-provided",
    }
    write_json(out / "launch-fingerprint.json", metadata)

    child: subprocess.Popen[bytes] | None = None
    stop_requested = False

    def forward(signum: int, _frame: object) -> None:
        nonlocal stop_requested
        stop_requested = True
        if child is not None and child.poll() is None:
            try:
                child.send_signal(signum)
            except ProcessLookupError:
                pass

    signal.signal(signal.SIGINT, forward)
    signal.signal(signal.SIGTERM, forward)
    stderr_stream = trace_log.open("wb") if args.trace else None
    try:
        # Popen returns after fork/exec, and sampling begins before any delayed
        # pgrep/PID discovery. stdout/stdin remain the user's real tty.
        child = subprocess.Popen(command, cwd=os.getcwd(), env=env, stdin=None, stdout=None, stderr=stderr_stream)
        child_created = time.monotonic()
        metadata["child_created_monotonic"] = child_created
        metadata["child_identity"] = identity(child.pid)
        write_json(out / "launch-fingerprint.json", metadata)

        process_previous: tuple[int, float] | None = None
        thread_previous: dict[int, tuple[int, float]] = {}
        samples: list[dict[str, object]] = []
        thread_samples: list[dict[str, object]] = []
        next_sample = child_created
        deadline = None if args.duration <= 0 else child_created + args.duration
        sample_number = 0
        while child.poll() is None and (deadline is None or time.monotonic() < deadline):
            now = time.monotonic()
            if now < next_sample:
                time.sleep(min(next_sample - now, 0.005))
                continue
            stat = proc_stat(child.pid)
            if stat is None:
                break
            elapsed = now - child_created
            total = int(stat["utime"]) + int(stat["stime"])
            if process_previous is None:
                cpu = 0.0
            else:
                old_total, old_at = process_previous
                cpu = max(0.0, (total - old_total) / HZ / max(now - old_at, 1e-6) * 100.0)
            process_previous = (total, now)
            status = read_status(child.pid)
            io = read_io(child.pid)
            sample = {
                "sample": sample_number, "monotonic_s": now, "elapsed_ms": elapsed * 1000.0,
                "pid": child.pid, "cpu_pct_one_core": cpu, "utime_ticks": stat["utime"], "stime_ticks": stat["stime"],
                "rss_kb": status.get("VmRSS", ""), "vmsize_kb": status.get("VmSize", ""),
                "threads": status.get("Threads", stat["threads"]), "voluntary_ctx": status.get("voluntary_ctxt_switches", ""),
                "nonvoluntary_ctx": status.get("nonvoluntary_ctxt_switches", ""), **{f"io_{k}": v for k, v in io.items()},
            }
            samples.append(sample)
            for thread in thread_rows(child.pid):
                tid = int(thread["tid"])
                ticks = int(thread["utime"]) + int(thread["stime"])
                old = thread_previous.get(tid)
                thread_cpu = 0.0 if old is None else max(0.0, (ticks - old[0]) / HZ / max(now - old[1], 1e-6) * 100.0)
                thread_previous[tid] = (ticks, now)
                thread_samples.append({"sample": sample_number, "monotonic_s": now, "elapsed_ms": elapsed * 1000.0, "pid": child.pid, "tid": tid, "name": thread["name"], "cpu_pct_one_core": thread_cpu, "utime_ticks": thread["utime"], "stime_ticks": thread["stime"]})
            sample_number += 1
            cadence = args.interval if elapsed < 10.0 else args.later_interval
            cadence = min(cadence, 0.05 if elapsed < 10.0 else 0.25)
            next_sample = now + max(cadence, 0.001)
        if child.poll() is None:
            # A bounded capture must not leave the TUI behind after its
            # requested window; SIGTERM still follows the normal cleanup path.
            child.terminate()
        return_code = child.wait()
    finally:
        if stderr_stream is not None:
            stderr_stream.close()

    metadata["child_exit_code"] = return_code if child is not None else "unstarted"
    metadata["capture_elapsed_s"] = time.monotonic() - started
    write_json(out / "launch-fingerprint.json", metadata)
    if 'samples' in locals() and samples:
        with (out / "process-samples.csv").open("w", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=list(samples[0].keys()), extrasaction="ignore")
            writer.writeheader(); writer.writerows(samples)
        with (out / "thread-samples.csv").open("w", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=list(thread_samples[0].keys()) if thread_samples else ["sample"], extrasaction="ignore")
            writer.writeheader(); writer.writerows(thread_samples)
        peak = max(samples, key=lambda row: float(row["cpu_pct_one_core"]))
        # A sample represents the interval until the next sample.  Report an
        # interval estimate as well as counts so short startup bursts are not
        # misreported as a number of samples or whole seconds.
        def threshold_duration(threshold: float) -> float:
            total = 0.0
            for current, following in zip(samples, samples[1:]):
                if float(current["cpu_pct_one_core"]) >= threshold:
                    total += max(0.0, float(following["elapsed_ms"]) - float(current["elapsed_ms"]))
            return total

        write_json(out / "summary.json", {
            "sample_count": len(samples), "first_sample_elapsed_ms": samples[0]["elapsed_ms"],
            "peak_cpu_pct_one_core": peak["cpu_pct_one_core"], "peak_elapsed_ms": peak["elapsed_ms"],
            "above_50_sample_count": sum(1 for row in samples if float(row["cpu_pct_one_core"]) >= 50.0),
            "above_80_sample_count": sum(1 for row in samples if float(row["cpu_pct_one_core"]) >= 80.0),
            "above_50_estimated_ms": threshold_duration(50.0),
            "above_80_estimated_ms": threshold_duration(80.0),
            # Keep the P003 field names as aliases for consumers that already
            # read them; they now contain interval estimates rather than raw
            # sample counts.
            "above_50_ms": threshold_duration(50.0),
            "above_80_ms": threshold_duration(80.0),
            "sample_interval_requirement": "<=50ms first 10s; <=250ms next 30s",
        })
    print(f"P003_ARTIFACT={out}", file=sys.stderr)
    return return_code if child is not None else 1


if __name__ == "__main__":
    raise SystemExit(main())
