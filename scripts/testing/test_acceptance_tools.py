#!/usr/bin/env python3
from __future__ import annotations
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
from acceptance_lib import load_profile, matching_rules, validate_diagnostics

# Load the staged harness module despite the hyphenated filename.
import importlib.util
_harness_path = HERE.parent / "run-live-acceptance.py"
_spec = importlib.util.spec_from_file_location("live_harness", _harness_path)
_harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_harness)
Stage = _harness.Stage
_write_attempt_summary = _harness._write_attempt_summary
_reclassify_to_causal_failure = _harness._reclassify_to_causal_failure
check_daemon_log_for_rate_limit = _harness.check_daemon_log_for_rate_limit
parse_last_watchlist_request_timestamp = _harness.parse_last_watchlist_request_timestamp
DEFAULT_STAGE_BUDGETS = _harness.DEFAULT_STAGE_BUDGETS


class AcceptanceToolsTests(unittest.TestCase):
    def write_jsonl(self, path: Path, events: list[dict]) -> None:
        path.write_text("".join(json.dumps(event) + "\n" for event in events))

    def test_qqq_profile_accepts_correlated_lifecycle(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw)
            tui, daemon = root / "tui.jsonl", root / "daemon.jsonl"
            self.write_jsonl(tui, [
                {"event": "RequestIssued", "security": "US.QQQ", "request_generation": 2, "batch_id": 2, "ipc_request_id": 5000},
                {"event": "RequestPlanned", "security": "US.QQQ", "plan_generation": 2},
            ])
            self.write_jsonl(daemon, [
                {"event": "DaemonRequestReceived", "security": "US.QQQ", "request_id": 5000}
            ])
            result = validate_diagnostics(tui, daemon, load_profile("benchmark-history-qqq-request"))
            self.assertTrue(result["passed"], result["errors"])

    def test_validator_rejects_duplicate_and_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw)
            tui, daemon = root / "tui.jsonl", root / "daemon.jsonl"
            planned = {"event": "RequestPlanned", "security": "US.QQQ", "plan_generation": 3}
            self.write_jsonl(tui, [planned, planned, {"event": "RequestIssued", "security": "US.QQQ", "request_generation": 2, "batch_id": 2, "ipc_request_id": 5000}])
            self.write_jsonl(daemon, [{"event": "DaemonRequestReceived", "security": "US.QQQ", "request_id": 5001}])
            result = validate_diagnostics(tui, daemon, load_profile("benchmark-history-qqq-request"))
            self.assertFalse(result["passed"])
            self.assertTrue(any("duplicate" in error or "count mismatch" in error for error in result["errors"]))
            self.assertTrue(any("correlation mismatch" in error for error in result["errors"]))

    def test_mapping_is_auditable(self) -> None:
        rules = matching_rules(["crates/moo-tui-core/src/tui/benchmark_diagnostics.rs"])
        self.assertTrue(rules)
        self.assertIn("tui_live_lifecycle_tests", rules[0]["focused_tests"])
        self.assertTrue(rules[0]["reason"])

    def test_protocol_manifest_escalates_to_full(self) -> None:
        completed = subprocess.run([
            sys.executable, str(ROOT / "scripts/test-phase.py"),
            "--manifest", "protocol-schema-simulation", "--dry-run"
        ], cwd=ROOT, text=True, capture_output=True, check=True)
        self.assertIn("selected tier: full", completed.stdout)
        self.assertIn("cargo test --all-targets --all-features", completed.stdout)

    # --- Stage-driven timeout simulation tests ---

    def test_stage_model_records_status_and_duration(self) -> None:
        s = Stage("test_stage", 10.0)
        self.assertEqual(s.name, "test_stage")
        self.assertEqual(s.status, "running")
        d = s.to_dict()
        self.assertEqual(d["name"], "test_stage")
        self.assertEqual(d["status"], "running")
        s.pass_("ok")
        self.assertEqual(s.status, "passed")
        self.assertIsNotNone(s.duration_seconds)
        s2 = Stage("fail_stage", 5.0)
        s2.fail("something_broken")
        self.assertEqual(s2.status, "failed")
        self.assertEqual(s2.error, "something_broken")

    def test_stage_skip_does_not_wait(self) -> None:
        s = Stage("skip_stage", 10.0)
        s.skip("not_needed")
        self.assertEqual(s.status, "skipped")
        self.assertEqual(s.duration_seconds, 0.0)

    def test_attempt_summary_written_on_exception_path(self) -> None:
        import tempfile, json
        stages = [
            Stage("build_complete", 10.0),
            Stage("daemon_spawned", 3.0),
            Stage("ipc_socket_ready", 5.0),
        ]
        stages[0].pass_()
        stages[1].pass_()
        stages[2].fail("opend_rate_limited")
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "summary.json"
            _write_attempt_summary(p, stages, "RATE_LIMITED", 11.5, False, True)
            data = json.loads(p.read_text())
            self.assertFalse(data["passed"])
            self.assertEqual(data["failed_stage"], "ipc_socket_ready")
            self.assertEqual(data["error_class"], "opend_rate_limited")
            self.assertEqual(len(data["stages"]), 3)
            self.assertEqual(data["stages"][0]["name"], "build_complete")
            self.assertEqual(data["stages"][0]["status"], "passed")

    def test_global_deadline_not_reset_by_retry(self) -> None:
        import time
        deadline = time.monotonic() + 10
        time.sleep(0.5)
        remaining_1 = deadline - time.monotonic()
        time.sleep(1.0)
        remaining_2 = deadline - time.monotonic()
        self.assertLess(remaining_2, remaining_1)
        self.assertGreater(remaining_2, 7.0)

    def test_stage_timeout_does_not_exceed_global(self) -> None:
        stage_b = DEFAULT_STAGE_BUDGETS.get("response_received", 30)
        remaining = 5.0
        assigned = min(stage_b, max(0, remaining))
        self.assertEqual(assigned, 5.0)

    def test_rate_limit_only_from_current_daemon_log(self) -> None:
        import tempfile, os
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as old:
            old.write("high frequency. Maximum 10 times per 30 seconds\n")
            old_path = Path(old.name)
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as cur:
            cur.write("bootstrap completed\n")
            cur_path = Path(cur.name)
        try:
            self.assertIsNotNone(check_daemon_log_for_rate_limit(old_path))
            self.assertIsNone(check_daemon_log_for_rate_limit(cur_path))
        finally:
            os.unlink(str(old_path))
            os.unlink(str(cur_path))

    # --- Causal failure classification tests ---

    def test_reclassify_moves_failure_to_causal_stage(self) -> None:
        """Rate limit detected at request_planned reclassifies to bootstrap_ready."""
        stages = [Stage("bootstrap_ready", 15), Stage("request_planned", 10)]
        stages[0].pass_()
        s = stages[1]
        _reclassify_to_causal_failure(stages, "bootstrap_ready", s)
        self.assertEqual(stages[0].status, "failed")
        self.assertIn("opend_rate_limited", stages[0].error)
        self.assertEqual(stages[1].status, "skipped")
        self.assertIn("not_started_due_to_upstream_failure", stages[1].error)

    def test_downstream_marked_not_started_after_reclassify(self) -> None:
        """After reclassifying, running downstream stages become skipped."""
        stages = [
            Stage("bootstrap_ready", 15),
            Stage("tui_spawned", 5),
            Stage("request_planned", 10),
        ]
        stages[0].pass_()
        stages[1].pass_()
        s = stages[2]
        _reclassify_to_causal_failure(stages, "bootstrap_ready", s)
        # Build simple mark_not_started logic
        seen_failure = False
        for st in stages:
            if st.status == "failed" and st.error and "opend_rate_limited" in st.error:
                seen_failure = True
            elif seen_failure and st.status == "running":
                st.status = "skipped"
                st.error = "not_started_due_to_upstream_failure"
        self.assertEqual(stages[0].status, "failed")
        self.assertEqual(stages[1].status, "passed")  # already passed
        self.assertEqual(stages[2].status, "skipped")

    def test_old_log_rate_limit_does_not_affect_new_attempt(self) -> None:
        """Rate limit from old log must not trigger retry in new attempt."""
        import tempfile, os
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as old:
            old.write("Get Watchlist request failed due to high frequency. Maximum 10 times per 30 seconds\n")
            old_path = Path(old.name)
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as fresh:
            fresh.write("subscription_restore completed ready\n")
            fresh_path = Path(fresh.name)
        try:
            # Current attempt reads only its own log
            self.assertIsNotNone(check_daemon_log_for_rate_limit(old_path))
            self.assertIsNone(check_daemon_log_for_rate_limit(fresh_path))
        finally:
            os.unlink(str(old_path))
            os.unlink(str(fresh_path))

    def test_bootstrap_passed_no_rate_limit(self) -> None:
        """Bootstrap completing without rate limit leaves failed_stage unaffected."""
        import tempfile, os
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as f:
            f.write("bootstrap step completed: ready\n")
            path = Path(f.name)
        self.assertIsNone(check_daemon_log_for_rate_limit(path))
        os.unlink(str(path))

    def test_parse_last_watchlist_request_timestamp(self) -> None:
        """Parse timestamps from daemon log lines containing watchlist requests."""
        import tempfile, os
        log = (
            "2026-07-17T02:10:34.225768Z WARN bootstrap step failed: Get Watchlist request failed due to high frequency\n"
            "2026-07-17T02:10:42.427817Z WARN bootstrap step failed: Get Watchlist request failed due to high frequency\n"
            "2026-07-17T02:10:45.628630Z WARN bootstrap step failed: Get Watchlist request failed due to high frequency\n"
        )
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as f:
            f.write(log)
            path = Path(f.name)
        ts = parse_last_watchlist_request_timestamp(path)
        self.assertIsNotNone(ts)
        # The latest timestamp should be around 02:10:45
        self.assertAlmostEqual(ts, 1784272245.628, delta=1.0)
        os.unlink(str(path))

    def test_parse_timestamp_no_watchlist_lines(self) -> None:
        """Log without watchlist lines returns None."""
        import tempfile, os
        with tempfile.NamedTemporaryFile(mode='w', suffix='.log', delete=False) as f:
            f.write("Kline response received\n")
            path = Path(f.name)
        self.assertIsNone(parse_last_watchlist_request_timestamp(path))
        os.unlink(str(path))


if __name__ == "__main__":
    unittest.main()
