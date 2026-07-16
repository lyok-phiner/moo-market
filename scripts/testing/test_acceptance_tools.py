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
        rules = matching_rules(["src/tui/benchmark_diagnostics.rs"])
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


if __name__ == "__main__":
    unittest.main()
