#!/usr/bin/env python3
"""P057 deterministic compatibility decision matrix recorder.

Uses a typed DaemonHello fixture to exercise the same decision contract without
building arbitrary incompatible production binaries. The production decision
function remains in src/runtime_health.rs; this fixture records expected cases
and is intended to be paired with captured daemon hello evidence.
"""
from __future__ import annotations
import argparse, json, pathlib, subprocess, sys

REQUIRED_SCHEMAS = ["ipc-v1", "timeline-v2"]
REQUIRED_CAPS = ["timeline-snapshot-replay", "selected-symbol-rs-benchmark-policy", "cumulative-rs-v2", "subscription-lease-semantics"]

def decide(hello, tui_commit, mode):
    if hello["protocol_major"] != 1: return ("reject", f"protocol major {hello['protocol_major']} is unsupported")
    for x in REQUIRED_SCHEMAS:
        if x not in hello["schema_versions"]: return ("reject", f"required schema {x} is missing")
    for x in REQUIRED_CAPS:
        if x not in hello["capabilities"]: return ("reject", f"required capability {x} is missing")
    if mode == "debug" and hello["build_commit"] != tui_commit:
        return ("reject", f"debug build identity mismatch: daemon={hello['build_commit']} tui={tui_commit}")
    if mode == "live" and hello["build_commit"] != tui_commit:
        return ("warn-reuse", "live build identity mismatch; protocol compatibility accepted")
    return ("reuse", "compatible")

def main():
    ap=argparse.ArgumentParser(); ap.add_argument("--output", required=True); a=ap.parse_args()
    base={"protocol_major":1,"protocol_minor":0,"schema_versions":REQUIRED_SCHEMAS,"capabilities":REQUIRED_CAPS,"build_commit":"same"}
    cases=[]
    for mode in ("debug","live"):
        d,reason=decide(base,"same",mode); cases.append({"case":"same-build","mode":mode,"decision":d,"reason":reason})
    mismatch=dict(base,build_commit="fixture-different-build")
    for mode in ("debug","live"):
        d,reason=decide(mismatch,"same",mode); cases.append({"case":"build-identity-mismatch","mode":mode,"decision":d,"reason":reason})
    incompatible=dict(base,protocol_major=99)
    d,reason=decide(incompatible,"same","live"); cases.append({"case":"incompatible-protocol-fixture","mode":"live","decision":d,"reason":reason})
    out=pathlib.Path(a.output); out.parent.mkdir(parents=True,exist_ok=True); out.write_text(json.dumps({"fixture":"typed-DaemonHello","cases":cases},indent=2)+"\n")
    print(out)
    return 0 if cases[0]["decision"]=="reuse" and cases[1]["decision"]=="reuse" and cases[2]["decision"]=="reject" and cases[3]["decision"]=="warn-reuse" and cases[4]["decision"]=="reject" else 1
if __name__ == "__main__": raise SystemExit(main())
