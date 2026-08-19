#!/usr/bin/env python3
"""Small comparator for P171 tracing records (logfmt tracing output)."""
import re
import sys
from collections import defaultdict

KV = re.compile(r'(\w+)=((?:"[^"]*")|(?:\S+))')

def records(path):
    out = []
    try:
        handle = open(path, errors="replace")
    except FileNotFoundError:
        return out
    for line in handle:
        if "candle.verify" not in line:
            continue
        vals = {k: v.strip('"') for k, v in KV.findall(line)}
        record = vals.get("record")
        if record in {"MOOMOO_SOURCE", "APP_NATIVE_STATE", "TUI_STATE"}:
            out.append(vals)
    return out

def key(r):
    return (r.get("symbol", ""), r.get("session_date", ""),
            r.get("native_time_key", ""), r.get("slot", ""))

def main(argv):
    if len(argv) < 2:
        print("usage: verify-live-candles.py daemon.log tui.log [symbol]", file=sys.stderr)
        return 2
    all_records = records(argv[0]) + records(argv[1])
    if len(argv) > 2:
        all_records = [r for r in all_records if r.get("symbol") == argv[2]]
    grouped = defaultdict(dict)
    for r in all_records:
        grouped[key(r)][r["record"]] = r
    matches = mismatches = missing = 0
    for k, rs in sorted(grouped.items()):
        source = rs.get("MOOMOO_SOURCE")
        app = rs.get("APP_NATIVE_STATE")
        tui = rs.get("TUI_STATE")
        if not source:
            continue
        if not app:
            print("MISSING_APP", *k)
            missing += 1
            continue
        fields = ("open", "high", "low", "close", "volume")
        ok = all(source.get(f) == app.get(f) for f in fields)
        if tui:
            ok = ok and all(source.get(f) == tui.get(f) for f in fields if f in tui)
        status = "MATCH" if ok else "MISMATCH"
        print(status, *k, "revision=" + app.get("revision", ""))
        if ok: matches += 1
        else: mismatches += 1
    print(f"SUMMARY source={sum(r.get('record') == 'MOOMOO_SOURCE' for r in all_records)} app={sum(r.get('record') == 'APP_NATIVE_STATE' for r in all_records)} tui={sum(r.get('record') == 'TUI_STATE' for r in all_records)} matches={matches} mismatches={mismatches} missing_app={missing}")
    return 0 if matches and not mismatches else 1

if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
