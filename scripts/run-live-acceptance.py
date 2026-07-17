#!/usr/bin/env python3
"""Stage-driven live acceptance harness with global deadline and per-attempt isolation."""
from __future__ import annotations

import argparse
import json
import os
import re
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


# Stage budgets (seconds). Profile can override via stage_budgets key.
DEFAULT_STAGE_BUDGETS = {
    "build_complete": 60,
    "daemon_spawned": 3,
    "ipc_socket_ready": 5,
    "bootstrap_ready": 15,
    "tui_spawned": 5,
    "request_planned": 10,
    "request_issued": 5,
    "daemon_received": 10,
    "response_received": 30,
    "cache_ready": 5,
    "cooldown": 5,
    "cleanup": 5,
}


def refuse_unowned(paths: list[Path]) -> None:
    existing = [str(path) for path in paths if path.exists()]
    if existing:
        raise RuntimeError("refusing to remove unowned existing paths: " + ", ".join(existing))


def wait_for_socket(path: Path, budget: float) -> None:
    deadline = time.monotonic() + budget
    while time.monotonic() < deadline:
        if path.exists() and path.is_socket():
            return
        time.sleep(0.1)
    raise TimeoutError("ipc_socket_ready")


def check_daemon_log_for_rate_limit(path: Path) -> str | None:
    if not path.exists():
        return None
    text = path.read_text()
    m = re.search(r"high frequency\. Maximum 10 times per 30 seconds", text)
    return m.group(0) if m else None


def parse_last_watchlist_request_timestamp(path: Path) -> float | None:
    """Parse the daemon log for the last GetUserSecurity/GetWatchlist
    request timestamp. Returns epoch seconds or None if not found.
    """
    if not path.exists():
        return None
    import re
    text = path.read_text()
    # The daemon log has timestamps in ISO-8601-like format:
    # 2026-07-17T02:10:34.225768Z
    latest: float | None = None
    for line in text.splitlines():
        if "GetUserSecurity" in line or "GetWatchlist" in line or "Watchlist" in line or "get_watchlist" in line:
            m = re.match(r"(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d+)Z", line)
            if m:
                try:
                    from datetime import datetime
                    dt = datetime.strptime(m.group(1), "%Y-%m-%dT%H:%M:%S.%f")
                    ts = dt.timestamp()
                    if latest is None or ts > latest:
                        latest = ts
                except ValueError:
                    continue
    return latest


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


def now_ms() -> int:
    return int(time.time() * 1000)


class Stage:
    """Record of one stage attempt."""
    def __init__(self, name: str, budget: float):
        self.name = name
        self.budget = budget
        self.started_at = now_ms()
        self.completed_at: int | None = None
        self.duration_seconds: float | None = None
        self.status: str = "running"
        self.error: str | None = None
        self.last_observed_event: str | None = None

    def fail(self, error: str):
        self.completed_at = now_ms()
        self.duration_seconds = round((self.completed_at - self.started_at) / 1000, 3)
        self.status = "failed"
        self.error = error

    def pass_(self, event: str | None = None):
        self.completed_at = now_ms()
        self.duration_seconds = round((self.completed_at - self.started_at) / 1000, 3)
        self.status = "passed"
        self.last_observed_event = event

    def skip(self, reason: str = ""):
        self.completed_at = now_ms()
        self.duration_seconds = 0.0
        self.status = "skipped"
        self.error = reason

    def to_dict(self) -> dict:
        return {
            "name": self.name, "budget": round(self.budget, 3),
            "started_at": self.started_at, "completed_at": self.completed_at,
            "duration_seconds": self.duration_seconds, "status": self.status,
            "error": self.error, "last_observed_event": self.last_observed_event,
        }


def run_attempt(profile: dict, args: argparse.Namespace, attempt_dir: Path,
                budget: float, stage_budgets: dict[str, float]) -> dict:
    """Run one acceptance attempt with stage-driven timeouts.

    Returns attempt summary dict. Raises RuntimeError("RATE_LIMITED")
    only when the current owned daemon hits an OpenD rate limit.
    """
    attempt_dir.mkdir(parents=True, exist_ok=True)
    socket_path = Path(args.socket_path).resolve()
    # Per-attempt diagnostic files.
    tui_diag = attempt_dir / "tui.jsonl"
    daemon_diag = attempt_dir / "daemon.jsonl"
    state_path = attempt_dir / "subscriptions.json"
    ownership_path = attempt_dir / "ownership.json"
    daemon_log = attempt_dir / "daemon.log"
    tui_output = attempt_dir / "tui-session.log"
    validation_path = attempt_dir / "validation.json"
    owned_files = [socket_path, tui_diag, daemon_diag, state_path]
    refuse_unowned(owned_files)

    stages: list[Stage] = []
    attempt_summary_path = attempt_dir / "attempt-summary.json"
    causal_stage: str | None = None  # tracks earliest causal failure
    def mark_not_started_downstream():
        """Mark all stages after the causal failure as not started."""
        seen_failure = False
        for st in stages:
            if st.status == "failed" and st.error and "opend_rate_limited" in st.error:
                seen_failure = True
            elif seen_failure and st.status == "running":
                st.status = "skipped"
                st.error = "not_started_due_to_upstream_failure"
                st.completed_at = now_ms()
                st.duration_seconds = 0.0
    def add_stage(name: str, b: float | None = None) -> Stage:
        if b is None:
            b = stage_budgets.get(name, 5)
        s = Stage(name, min(b, max(0, budget - (time.monotonic() - run_start))))
        stages.append(s)
        return s

    run_start = time.monotonic()
    remaining = lambda: max(0.0, budget - (time.monotonic() - run_start))
    daemon: subprocess.Popen | None = None
    tui: subprocess.Popen | None = None
    reader_stop = threading.Event()
    reader: threading.Thread | None = None
    cleanup: dict[str, str] = {}
    error: str | None = None
    gate_time: float | None = None
    attempted_build = False
    rate_limited = False

    try:
        # --- build_complete ---
        s = add_stage("build_complete", 60)
        if not args.skip_build:
            argv = ["cargo", "build", "--bin", "moo-daemon", "--bin", "moo-tui"]
            r = subprocess.run(argv, cwd=ROOT)
            if r.returncode:
                s.fail(f"build failed: {r.returncode}")
                raise RuntimeError(s.error)
            attempted_build = True
        s.pass_()

        # --- daemon_spawned ---
        s = add_stage("daemon_spawned")
        daemon_env = os.environ.copy()
        daemon_env.update(profile.get("environment", {}))
        daemon_env["MOO_IPC_SOCKET_PATH"] = str(socket_path)
        daemon_env["MOO_SUBSCRIPTION_STATE_PATH"] = str(state_path)
        daemon_env["MOO_BENCHMARK_DIAGNOSTIC_PATH"] = str(daemon_diag)
        if args.config_path:
            daemon_env["MOO_CONFIG_PATH"] = str(Path(args.config_path).resolve())
        daemon_log_handle = daemon_log.open("wb")
        daemon = subprocess.Popen(
            [str(ROOT / "target/debug/moo-daemon")], cwd=ROOT, env=daemon_env,
            stdout=daemon_log_handle, stderr=subprocess.STDOUT, preexec_fn=os.setsid,
        )
        if daemon.poll() is not None:
            s.fail(f"daemon exited immediately: {daemon.returncode}")
            raise RuntimeError(s.error)
        s.pass_()

        # --- ipc_socket_ready ---
        s = add_stage("ipc_socket_ready")
        try:
            wait_for_socket(socket_path, s.budget)
            s.pass_()
        except TimeoutError:
            if check_daemon_log_for_rate_limit(daemon_log):
                rate_limited = True
                s.fail("opend_rate_limited")
                raise RuntimeError("RATE_LIMITED")
            if daemon.poll() is not None:
                s.fail(f"daemon exited: {daemon.returncode}")
                raise RuntimeError(s.error)
            s.fail("socket_not_ready")
            raise RuntimeError(s.error)

        # --- bootstrap_ready ---
        s = add_stage("bootstrap_ready")
        bs_deadline = time.monotonic() + s.budget
        bootstrap_ok = False
        while time.monotonic() < bs_deadline:
            if daemon.poll() is not None:
                if check_daemon_log_for_rate_limit(daemon_log):
                    rate_limited = True
                    s.fail("opend_rate_limited")
                    raise RuntimeError("RATE_LIMITED")
                s.fail(f"daemon exited: {daemon.returncode}")
                raise RuntimeError(s.error)
            # Check daemon log for bootstrap completion signals.
            if daemon_log.exists():
                log_text = daemon_log.read_text()
                if "watchlist remains unavailable after bounded bootstrap retries" in log_text:
                    s.pass_("bootstrap exhausted")
                    bootstrap_ok = True
                    break
                if re.search(r"bootstrap.*completed.*ready", log_text):
                    s.pass_("bootstrap complete")
                    bootstrap_ok = True
                    break
                if check_daemon_log_for_rate_limit(daemon_log):
                    rate_limited = True
                    s.fail("opend_rate_limited")
                    raise RuntimeError("RATE_LIMITED")
            time.sleep(0.2)
        if not bootstrap_ok:
            if check_daemon_log_for_rate_limit(daemon_log):
                rate_limited = True
                s.fail("opend_rate_limited")
                raise RuntimeError("RATE_LIMITED")
            s.fail("bootstrap_timeout")
            raise RuntimeError(s.error)
        # After bootstrap (passed or exhausted), check for rate limit.
        if check_daemon_log_for_rate_limit(daemon_log):
            rate_limited = True
            s.fail("opend_rate_limited")
            raise RuntimeError("RATE_LIMITED")

        # --- tui_spawned ---
        s = add_stage("tui_spawned")
        tui_env = os.environ.copy()
        tui_env.update(profile.get("environment", {}))
        tui_env["MOO_IPC_SOCKET_PATH"] = str(socket_path)
        tui_env["MOO_BENCHMARK_DIAGNOSTIC_PATH"] = str(tui_diag)
        tui_env["TERM"] = tui_env.get("TERM", "xterm-256color")
        if args.config_path:
            tui_env["MOO_CONFIG_PATH"] = str(Path(args.config_path).resolve())
        master, slave = pty.openpty()
        import fcntl, struct, termios
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", args.terminal_rows, args.terminal_cols, 0, 0))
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
        if tui.poll() is not None:
            s.fail(f"TUI exited immediately: {tui.returncode}")
            raise RuntimeError(s.error)
        # Wait briefly for TUI to initialize
        time.sleep(0.5)
        s.pass_()

        # --- request_planned ---
        s = add_stage("request_planned")
        d = time.monotonic() + s.budget
        found = False
        while time.monotonic() < d:
            if tui.poll() is not None:
                raise RuntimeError(f"TUI exited: {tui.returncode}")
            events, _ = read_jsonl(tui_diag)
            for ev in events:
                if ev.get("event") == "RequestPlanned" and ev.get("security") == profile.get("security", "US.CIBR"):
                    s.pass_(ev.get("security"))
                    found = True
                    break
            if found:
                break
            if check_daemon_log_for_rate_limit(daemon_log):
                rate_limited = True
                _reclassify_to_causal_failure(stages, "bootstrap_ready", s)
                causal_stage = "bootstrap_ready"
                mark_not_started_downstream()
                raise RuntimeError("RATE_LIMITED")
            time.sleep(0.2)
        if not found:
            if check_daemon_log_for_rate_limit(daemon_log):
                rate_limited = True
                _reclassify_to_causal_failure(stages, "bootstrap_ready", s)
                causal_stage = "bootstrap_ready"
                mark_not_started_downstream()
                raise RuntimeError("RATE_LIMITED")
            s.fail("request_planned_not_found")
            raise RuntimeError(s.error)

        # --- request_issued ---
        s = add_stage("request_issued")
        d = time.monotonic() + s.budget
        found = False
        while time.monotonic() < d:
            if tui.poll() is not None:
                raise RuntimeError(f"TUI exited: {tui.returncode}")
            events, _ = read_jsonl(tui_diag)
            for ev in events:
                if ev.get("event") == "RequestIssued" and ev.get("security") == profile.get("security", "US.CIBR"):
                    s.pass_(ev.get("security"))
                    found = True
                    break
            if found:
                break
            time.sleep(0.2)
        if not found:
            s.fail("request_issued_not_found")
            raise RuntimeError(s.error)

        # --- daemon_received ---
        s = add_stage("daemon_received")
        d = time.monotonic() + s.budget
        found = False
        while time.monotonic() < d:
            if daemon.poll() is not None:
                raise RuntimeError(f"daemon exited: {daemon.returncode}")
            events, _ = read_jsonl(daemon_diag)
            for ev in events:
                if ev.get("event") == "DaemonRequestReceived" and ev.get("security") == profile.get("security", "US.CIBR"):
                    s.pass_(ev.get("security"))
                    found = True
                    break
            if found:
                break
            time.sleep(0.2)
        if not found:
            s.fail("daemon_received_not_found")
            raise RuntimeError(s.error)

        # --- response_received ---
        s = add_stage("response_received")
        d = time.monotonic() + s.budget
        found = False
        while time.monotonic() < d:
            if daemon.poll() is not None:
                raise RuntimeError(f"daemon exited: {daemon.returncode}")
            if tui.poll() is not None:
                raise RuntimeError(f"TUI exited: {tui.returncode}")
            events, _ = read_jsonl(tui_diag)
            for ev in events:
                if ev.get("event") == "ResponseReceived" and ev.get("security") == profile.get("security", "US.CIBR"):
                    s.pass_(f"status={ev.get('status')} bars={ev.get('bar_count')}")
                    found = True
                    break
            if found:
                break
            time.sleep(0.2)
        if not found:
            s.fail("response_not_received")
            raise RuntimeError(s.error)

        # --- cache_ready ---
        s = add_stage("cache_ready")
        d = time.monotonic() + s.budget
        found = False
        last_status = None
        while time.monotonic() < d:
            events, _ = read_jsonl(tui_diag)
            for ev in events:
                if ev.get("event") == "ResponseAccepted" and ev.get("security") == profile.get("security", "US.CIBR"):
                    s.pass_(f"accepted bars={ev.get('bar_count')} gen={ev.get('generation')}")
                    found = True
                    break
                if ev.get("event") == "CacheTransition" and ev.get("security") == profile.get("security", "US.CIBR"):
                    last_status = f"transition {ev.get('from')}->{ev.get('to')}"
            if found:
                break
            time.sleep(0.2)
        if not found:
            s.fail(f"cache_not_ready; last_event={last_status}")
            raise RuntimeError(s.error)

        # --- cooldown ---
        cooldown_b = stage_budgets.get("cooldown", 5)
        if remaining() >= cooldown_b:
            s = add_stage("cooldown", cooldown_b)
            time.sleep(cooldown_b)
            s.pass_()
        else:
            s = add_stage("cooldown")
            s.skip(f"budget insufficient; {remaining():.1f}s remaining")
        # Send q to TUI
        try:
            os.write(master, b"q")
        except OSError:
            pass

        # --- final validator ---
        result = validate_diagnostics(tui_diag, daemon_diag, profile)
        write_json(validation_path, result)
        if not result["passed"]:
            s2 = add_stage("validator_final_gate")
            s2.fail("; ".join(result["errors"]))
            raise RuntimeError(s2.error)

    except RuntimeError as exc:
        error = str(exc)
        if "RATE_LIMITED" in str(exc):
            rate_limited = True
        _write_attempt_summary(attempt_summary_path, stages, error, time.monotonic() - run_start,
                               attempted_build, rate_limited, causal_stage)
        raise
    except Exception as exc:
        error = str(exc)
        _write_attempt_summary(attempt_summary_path, stages, error, time.monotonic() - run_start,
                               attempted_build, rate_limited, causal_stage)
        raise
    finally:
        if tui and tui.poll() is None:
            cleanup["tui"] = stop_child(tui, 3)
        if daemon and daemon.poll() is None:
            cleanup["daemon"] = stop_child(daemon, 5)
        try:
            if daemon:
                daemon.wait(timeout=1)
        except subprocess.TimeoutExpired:
            pass
        if 'daemon_log_handle' in dir():
            daemon_log_handle.close()
        reader_stop.set()
        if reader:
            reader.join(timeout=1)
        try:
            os.close(master)
        except (OSError, NameError):
            pass
        socket_path.unlink(missing_ok=True)
        state_path.unlink(missing_ok=True)
        ownership_path.unlink(missing_ok=True)

    elapsed = round(time.monotonic() - run_start, 3)
    last_stage = stages[-1].name if stages else None
    failed_stage = None
    for st in stages:
        if st.status == "failed":
            failed_stage = st.name
            break

    err_class = None
    if error:
        if rate_limited or "opend_rate_limited" in (error or ""):
            err_class = "opend_rate_limited"
        elif "validator_final_gate" in error:
            err_class = "validator_config_error"
        else:
            err_class = "stage_failure"

    # If causal_stage is set (rate limit detected downstream), use it.
    effective_failed = causal_stage or failed_stage
    summary = {
        "passed": False,
        "duration_seconds": round(elapsed, 3),
        "error": error, "error_class": err_class,
        "failed_stage": effective_failed, "last_completed_stage": last_stage,
        "stages": [st.to_dict() for st in stages],
        "cleanup": cleanup, "rate_limited": rate_limited,
        "build_attempted": attempted_build,
    }
    attempt_summary_path.parent.mkdir(parents=True, exist_ok=True)
    attempt_summary_path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    return {
        "passed": False,
        "duration_seconds": elapsed,
        "error": error,
        "error_class": err_class,
        "failed_stage": failed_stage,
        "last_completed_stage": last_stage or None,
        "stages": [st.to_dict() for st in stages],
        "cleanup": cleanup,
        "rate_limited": rate_limited,
        "build_attempted": attempted_build,
    }


def _reclassify_to_causal_failure(stages: list[Stage], causal_name: str,
                                   downstream: Stage) -> None:
    """When a downstream stage detects a rate limit, reclassify the
    failure to the actual causal stage and mark the downstream as skipped.
    """
    for st in stages:
        if st.name == causal_name:
            st.status = "failed"
            st.error = "opend_rate_limited"
            st.completed_at = now_ms()
            st.duration_seconds = round((st.completed_at - st.started_at) / 1000, 3)
            break
    downstream.status = "skipped"
    downstream.error = "not_started_due_to_upstream_failure"
    downstream.completed_at = now_ms()
    downstream.duration_seconds = 0.0


def _write_attempt_summary(path: Path, stages: list, error: str | None, elapsed: float,
                            build_attempted: bool, rate_limited: bool,
                            causal_failure: str | None = None) -> None:
    """Write attempt summary even on exception path.
    If causal_failure is set, use it as the authoritative failed_stage
    and recompute last_completed based on the causal chain.
    """
    last_completed = None
    for s in reversed(stages):
        if s.status == "passed":
            last_completed = s.name
            break
    failed = causal_failure
    if not failed:
        for s in stages:
            if s.status == "failed":
                failed = s.name
                break
    err_class = None
    if error:
        if rate_limited or "opend_rate_limited" in (error or ""):
            err_class = "opend_rate_limited"
        elif "validator_final_gate" in error:
            err_class = "validator_config_error"
        else:
            err_class = "stage_failure"
    summary = {
        "passed": False,
        "duration_seconds": round(elapsed, 3),
        "error": error, "error_class": err_class,
        "failed_stage": failed, "last_completed_stage": last_completed,
        "stages": [s.to_dict() for s in stages],
        "build_attempted": build_attempted, "rate_limited": rate_limited,
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", required=True)
    parser.add_argument("--socket-path", required=True)
    parser.add_argument("--tui-diagnostic-path")
    parser.add_argument("--daemon-diagnostic-path")
    parser.add_argument("--config-path")
    parser.add_argument("--timeout", type=float)
    parser.add_argument("--cooldown", type=float)
    parser.add_argument("--terminal-cols", type=int, default=160)
    parser.add_argument("--terminal-rows", type=int, default=45)
    parser.add_argument("--artifacts-dir", required=True)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    profile = load_profile(args.profile)
    artifacts = Path(args.artifacts_dir).resolve()
    artifacts.mkdir(parents=True, exist_ok=True)

    timeout = args.timeout if args.timeout is not None else float(profile.get("timeout", 45))
    cooldown = args.cooldown if args.cooldown is not None else float(profile.get("cooldown", 5))
    stage_budgets = dict(DEFAULT_STAGE_BUDGETS)
    stage_budgets.update(profile.get("stage_budgets", {}))
    stage_budgets["cooldown"] = cooldown

    config_path = generate_config(profile, artifacts)
    if config_path is not None:
        args.config_path = str(config_path)

    started_all = time.monotonic()
    global_deadline = started_all + timeout
    max_attempts = 2
    backoffs_designed = [31]
    attempt_log: list[dict] = []
    next_eligible_retry_at: float | None = None
    final_summary = None

    for attempt in range(1, max_attempts + 1):
        remaining_budget = global_deadline - time.monotonic()
        if remaining_budget < 10:
            final_summary = {
                "passed": False, "error": f"global budget exhausted after {attempt - 1} attempts",
                "error_class": "budget_exhausted",
            }
            break

        entry: dict = {"attempt": attempt}
        if attempt > 1:
            # Compute backoff from the last known request timestamp.
            if next_eligible_retry_at is not None:
                wait = max(0, next_eligible_retry_at - time.monotonic())
            else:
                wait = backoffs_designed[attempt - 2] if attempt - 2 < len(backoffs_designed) else 31
            if wait > remaining_budget - 10:
                wait = max(0, remaining_budget - 10)
            entry["backoff"] = round(wait, 1)
            print(f"[stage] backoff attempt {attempt}/{max_attempts}: {wait:.1f}s, budget remaining {remaining_budget:.1f}s", file=sys.stderr)
            time.sleep(wait)
            remaining_budget = global_deadline - time.monotonic()
            if remaining_budget < 10:
                final_summary = {
                    "passed": False, "error": f"budget exhausted after backoff attempt {attempt}",
                    "error_class": "budget_exhausted",
                }
                break

        # Clean owned paths.
        for p in [Path(args.socket_path),
                  Path(args.socket_path + ".subscriptions.json")]:
            p.unlink(missing_ok=True)

        attempt_dir = artifacts / f"attempt-{attempt}"
        shutil.rmtree(attempt_dir, ignore_errors=True)

        budget = min(remaining_budget, timeout)
        print(f"[stage] attempt {attempt}/{max_attempts} budget={budget:.1f}s", file=sys.stderr)
        a_start = time.monotonic()
        try:
            result = run_attempt(profile, args, attempt_dir, budget, stage_budgets)
        except (RuntimeError, Exception) as exc:
            err = str(exc)
            # Read attempt summary from disk (written on exception path).
            asp = attempt_dir / "attempt-summary.json"
            if asp.exists():
                try:
                    result = json.loads(asp.read_text())
                except Exception:
                    result = {"error": str(exc), "rate_limited": "RATE_LIMITED" in str(exc) or "opend_rate_limited" in str(exc)}
            else:
                result = {"error": str(exc), "rate_limited": "RATE_LIMITED" in str(exc) or "opend_rate_limited" in str(exc)}
            entry["result"] = result
            entry["rate_limited"] = result.get("rate_limited", False) or "RATE_LIMITED" in err
            entry["elapsed"] = round(time.monotonic() - a_start, 3)
            entry["error"] = result.get("error", err)
            attempt_log.append(entry)
            if result.get("rate_limited", False) or "RATE_LIMITED" in err:
                print(f"[stage] rate-limited attempt {attempt}: {entry['elapsed']}s", file=sys.stderr)
                # Compute next eligible retry time from last request timestamp.
                last_log = attempt_dir / "daemon.log"
                last_ts = parse_last_watchlist_request_timestamp(last_log)
                if last_ts is not None:
                    next_eligible_retry_at = last_ts + 31
                    print(f"[stage] next eligible retry at {next_eligible_retry_at:.1f} (+31s from last request)", file=sys.stderr)
                continue
            break
        else:
            entry["elapsed"] = round(time.monotonic() - a_start, 3)
            entry["result"] = result
            attempt_log.append(entry)
            final_summary = result
            break

    if final_summary is None:
        final_summary = {"passed": False, "error": "unknown failure", "error_class": "unknown"}

    # If final_summary lacks failed_stage but attempt_log has it, copy it.
    if not final_summary.get("failed_stage") and attempt_log:
        last_entry = attempt_log[-1]
        if "result" in last_entry and last_entry["result"]:
            r = last_entry["result"]
            final_summary["failed_stage"] = r.get("failed_stage")
            final_summary["last_completed_stage"] = r.get("last_completed_stage")
            final_summary["error_class"] = final_summary.get("error_class") or r.get("error_class")
            final_summary["error"] = final_summary.get("error") or r.get("error")

    # Copy last attempt's diagnostics to top-level artifacts.
    if attempt_log:
        last_entry = attempt_log[-1]
        if "result" in last_entry and last_entry["result"]:
            res = last_entry["result"]
            for src_name in ["tui.jsonl", "daemon.jsonl", "daemon.log", "tui-session.log", "validation.json"]:
                src = artifacts / f"attempt-{last_entry['attempt']}" / src_name
                if src.exists():
                    shutil.copy2(src, artifacts / src_name)

    total_elapsed = round(time.monotonic() - started_all, 3)

    # Build final summary.
    all_stages: list[dict] = []
    for entry in attempt_log:
        if "result" in entry and entry["result"]:
            for st in entry["result"].get("stages", []):
                all_stages.append(st)

    last_completed = None
    for st in reversed(all_stages):
        if st["status"] in ("passed", "skipped"):
            last_completed = st["name"]
            break

    summary = {
        "passed": final_summary.get("passed", False),
        "global_timeout_seconds": timeout,
        "duration_seconds": total_elapsed,
        "remaining_budget_seconds": round(max(0, global_deadline - time.monotonic()), 3),
        "attempts": len(attempt_log),
        "failed_stage": final_summary.get("failed_stage"),
        "last_completed_stage": last_completed,
        "error_class": final_summary.get("error_class"),
        "error": final_summary.get("error"),
        "stages": all_stages,
        "attempt_summaries": attempt_log,
        "backoff_seconds_total": sum(e.get("backoff", 0) for e in attempt_log),
    }
    write_json(artifacts / "live-summary.json", summary)
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0 if summary["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
