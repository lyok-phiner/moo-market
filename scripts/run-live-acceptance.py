#!/usr/bin/env python3
"""Reusable owned-process PTY live acceptance harness."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent / "testing"))
from acceptance_lib import ROOT, file_metadata, load_profile, read_jsonl, select as select_events, validate_diagnostics, write_json, generate_config


def refuse_unowned(paths: list[Path]) -> None:
    existing = [str(path) for path in paths if path.exists()]
    if existing:
        raise RuntimeError("refusing to remove unowned existing paths: " + ", ".join(existing))


def wait_for_socket(path: Path, daemon: subprocess.Popen, timeout: float) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if daemon.poll() is not None:
            raise RuntimeError(f"daemon exited before socket readiness: {daemon.returncode}")
        if path.exists() and path.is_socket():
            return
        time.sleep(0.1)
    raise TimeoutError(f"socket readiness timeout: {path}")


def gate_reached(profile: dict, tui_path: Path, daemon_path: Path) -> bool:
    gate = profile.get("gate")
    if not gate:
        return tui_path.exists() or daemon_path.exists()
    path = tui_path if gate["source"] == "tui" else daemon_path
    events, errors = read_jsonl(path)
    return not errors and len(select_events(events, gate)) >= gate.get("count", 1)


def drain_pty(master: int, output: Path, stop: threading.Event) -> None:
    with output.open("wb") as handle:
        while not stop.is_set():
            ready, _, _ = select.select([master], [], [], 0.2)
            if not ready:
                continue
            try:
                data = os.read(master, 65536)
            except OSError:
                break
            if not data:
                break
            handle.write(data)
            handle.flush()


def stop_child(process: subprocess.Popen, grace: float) -> str:
    if process.poll() is not None:
        return "already-exited"
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        return "already-exited"
    try:
        process.wait(timeout=grace)
        return "sigterm"
    except subprocess.TimeoutExpired:
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            return "sigterm"
        process.wait(timeout=2)
        return "sigkill"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", required=True)
    parser.add_argument("--socket-path", required=True)
    parser.add_argument("--tui-diagnostic-path", required=True)
    parser.add_argument("--daemon-diagnostic-path", required=True)
    parser.add_argument("--config-path")
    parser.add_argument("--timeout", type=float)
    parser.add_argument("--cooldown", type=float)
    parser.add_argument("--terminal-cols", type=int, default=160)
    parser.add_argument("--terminal-rows", type=int, default=45)
    parser.add_argument("--artifacts-dir", required=True)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    profile = load_profile(args.profile)
    timeout = args.timeout if args.timeout is not None else float(profile.get("timeout", 45))
    cooldown = args.cooldown if args.cooldown is not None else float(profile.get("cooldown", 10))
    artifacts = Path(args.artifacts_dir).resolve()
    artifacts.mkdir(parents=True, exist_ok=True)
    socket_path = Path(args.socket_path).resolve()
    tui_diag = Path(args.tui_diagnostic_path).resolve()
    daemon_diag = Path(args.daemon_diagnostic_path).resolve()
    state_path = Path(str(socket_path) + ".subscriptions.json")
    ownership_path = artifacts / "ownership.json"
    daemon_log = artifacts / "daemon.log"
    tui_output = artifacts / "tui-session.log"
    validation_path = artifacts / "validation.json"
    owned_files = [socket_path, tui_diag, daemon_diag, state_path]
    refuse_unowned(owned_files)

    # Generate config if profile specifies overrides.
    config_path = generate_config(profile, artifacts)
    if config_path is not None:
        args.config_path = str(config_path)

    commands: list[dict] = []
    started_all = time.monotonic()

    # Detect OpenD rate-limit errors from a prior daemon log and back off.
    prior_log = artifacts.parent / "live-final" / "daemon.log" if artifacts.parent.name == "phase-467" else None
    if prior_log and prior_log.exists():
        import re
        text = prior_log.read_text()
        if re.search(r"high frequency\. Maximum 10 times per 30 seconds", text):
            wait_time = 35
            print(f"[harness] prior run hit OpenD rate limit; waiting {wait_time}s before launch")
            time.sleep(wait_time)
    if not args.skip_build:
        argv = ["cargo", "build", "--bin", "moo-daemon", "--bin", "moo-tui"]
        started = time.monotonic()
        completed = subprocess.run(argv, cwd=ROOT)
        commands.append({"argv": argv, "exit_code": completed.returncode, "duration_seconds": round(time.monotonic() - started, 3)})
        if completed.returncode:
            return completed.returncode

    daemon_env = os.environ.copy()
    daemon_env.update(profile.get("environment", {}))
    daemon_env["MOO_IPC_SOCKET_PATH"] = str(socket_path)
    daemon_env["MOO_SUBSCRIPTION_STATE_PATH"] = str(state_path)
    daemon_env["MOO_BENCHMARK_DIAGNOSTIC_PATH"] = str(daemon_diag)
    if args.config_path:
        daemon_env["MOO_CONFIG_PATH"] = str(Path(args.config_path).resolve())
    daemon_handle = daemon_log.open("wb")
    daemon = subprocess.Popen(
        [str(ROOT / "target/debug/moo-daemon")], cwd=ROOT, env=daemon_env,
        stdout=daemon_handle, stderr=subprocess.STDOUT, preexec_fn=os.setsid,
    )

    master, slave = pty.openpty()
    import fcntl, struct, termios
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", args.terminal_rows, args.terminal_cols, 0, 0))
    tui: subprocess.Popen | None = None
    reader_stop = threading.Event()
    reader: threading.Thread | None = None
    cleanup: dict[str, str] = {}
    passed = False
    error: str | None = None
    gate_time = None
    try:
        wait_for_socket(socket_path, daemon, min(timeout, 30))
        tui_env = os.environ.copy()
        tui_env.update(profile.get("environment", {}))
        tui_env["MOO_IPC_SOCKET_PATH"] = str(socket_path)
        tui_env["MOO_BENCHMARK_DIAGNOSTIC_PATH"] = str(tui_diag)
        tui_env["TERM"] = tui_env.get("TERM", "xterm-256color")
        if args.config_path:
            tui_env["MOO_CONFIG_PATH"] = str(Path(args.config_path).resolve())
        tui = subprocess.Popen(
            [str(ROOT / "target/debug/moo-tui"), "--socket", str(socket_path)],
            cwd=ROOT, env=tui_env, stdin=slave, stdout=slave, stderr=slave, preexec_fn=os.setsid,
        )
        os.close(slave)
        reader = threading.Thread(target=drain_pty, args=(master, tui_output, reader_stop), daemon=True)
        reader.start()
        write_json(ownership_path, {
            "launcher_pid": os.getpid(), "owner_uid": os.getuid(),
            "daemon_pgid": daemon.pid, "tui_pgid": tui.pid,
            "owned_files": [str(path) for path in owned_files],
        })
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if daemon.poll() is not None:
                raise RuntimeError(f"daemon exited during acceptance: {daemon.returncode}")
            if tui.poll() is not None:
                raise RuntimeError(f"TUI exited during acceptance: {tui.returncode}")
            if gate_reached(profile, tui_diag, daemon_diag):
                gate_time = time.monotonic()
                break
            time.sleep(0.2)
        if gate_time is None:
            raise TimeoutError(f"profile gate not reached within {timeout}s")
        time.sleep(cooldown)
        try:
            os.write(master, b"q")
        except OSError:
            pass
        try:
            tui.wait(timeout=5)
            cleanup["tui"] = "q"
        except subprocess.TimeoutExpired:
            cleanup["tui"] = stop_child(tui, 3)
        result = validate_diagnostics(tui_diag, daemon_diag, profile)
        write_json(validation_path, result)
        passed = bool(result["passed"])
        if not passed:
            error = "; ".join(result["errors"])
    except Exception as exc:
        error = str(exc)
    finally:
        if tui and tui.poll() is None:
            cleanup["tui"] = stop_child(tui, 3)
        cleanup["daemon"] = stop_child(daemon, 5)
        daemon_handle.close()
        reader_stop.set()
        if reader:
            reader.join(timeout=1)
        try:
            os.close(master)
        except OSError:
            pass
        socket_path.unlink(missing_ok=True)
        state_path.unlink(missing_ok=True)
        ownership_path.unlink(missing_ok=True)

    summary = {
        "profile": profile["name"], "profile_path": profile["_path"], "passed": passed,
        "error": error, "duration_seconds": round(time.monotonic() - started_all, 3),
        "gate_seconds": round(gate_time - started_all, 3) if gate_time else None,
        "cooldown_seconds": cooldown, "commands": commands, "cleanup": cleanup,
        "pids": {"daemon": daemon.pid, "tui": tui.pid if tui else None},
        "paths": {"socket": str(socket_path), "tui_diagnostic": str(tui_diag), "daemon_diagnostic": str(daemon_diag)},
        "metadata": {"tui": file_metadata(tui_diag), "daemon": file_metadata(daemon_diag)},
    }
    write_json(artifacts / "live-summary.json", summary)
    if tui_diag.exists(): shutil.copy2(tui_diag, artifacts / "tui-diagnostic.jsonl")
    if daemon_diag.exists(): shutil.copy2(daemon_diag, artifacts / "daemon-diagnostic.jsonl")
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
