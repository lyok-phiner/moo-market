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
    # Source records carry the vendor time key while app/TUI records carry
    # normalized minute identity; slot is the shared native identity. The
    # latest record wins for repeated same-slot realtime updates.
    return (r.get("symbol", ""), r.get("session_date", ""), r.get("slot", ""))

def main(argv):
    if len(argv) < 2:
        print("usage: verify-live-candles.py daemon.log tui.log [symbol]", file=sys.stderr)
        return 2
    all_records = records(argv[0]) + records(argv[1])
    if len(argv) > 2:
        all_records = [r for r in all_records if r.get("symbol") == argv[2]]
    grouped = defaultdict(lambda: defaultdict(list))
    for r in all_records:
        grouped[key(r)][r["record"]].append(r)
    matches = mismatches = missing_app = missing_tui = 0
    fields = ("open", "high", "low", "close", "volume")
    for k, rs in sorted(grouped.items()):
        sources = rs.get("MOOMOO_SOURCE", [])
        apps = rs.get("APP_NATIVE_STATE", [])
        tuis = rs.get("TUI_STATE", [])
        if not sources:
            continue
        if not apps:
            print("MISSING_APP", *k)
            missing_app += 1
            continue
        app = apps[-1]
        # A source update may be in flight at shutdown. Pair the latest source
        # that is consistent with the latest downstream app state; only report
        # mismatch when no source revision agrees with the downstream state.
        source = next((candidate for candidate in reversed(sources)
                       if all(candidate.get(f) == app.get(f) for f in fields)), sources[-1])
        if not tuis:
            print("MISSING_TUI", *k)
            missing_tui += 1
            continue
        tui = tuis[-1]
        ok = all(source.get(f) == app.get(f) for f in fields)
        ok = ok and all(source.get(f) == tui.get(f) for f in fields if f in tui)
        status = "MATCH" if ok else "MISMATCH"
        print(status, *k, "source_time=" + source.get("native_time_key", ""), "revision=" + app.get("revision", ""))
        if ok: matches += 1
        else: mismatches += 1
    source_count = sum(r.get('record') == 'MOOMOO_SOURCE' for r in all_records)
    app_count = sum(r.get('record') == 'APP_NATIVE_STATE' for r in all_records)
    tui_count = sum(r.get('record') == 'TUI_STATE' for r in all_records)
    print(f"SUMMARY source={source_count} app={app_count} tui={tui_count} matches={matches} mismatches={mismatches} missing_app={missing_app} missing_tui={missing_tui}")
    return 0 if matches and not mismatches and not missing_app and not missing_tui else 1

if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
