#!/usr/bin/env python3
"""Low-dependency function sampler for moo runtime processes.

Uses gdb attach/detach rather than perf. It samples every thread and records
symbolized backtraces, making it suitable for debug builds when perf is not
available. No credentials or market payloads are written.
"""
import argparse, collections, os, subprocess, sys, time

ap = argparse.ArgumentParser()
ap.add_argument("pid", type=int)
ap.add_argument("--duration", type=float, default=30)
ap.add_argument("--interval", type=float, default=.25)
ap.add_argument("--output", required=True)
args = ap.parse_args()

counts = collections.Counter()
starts = time.monotonic()
with open(args.output, "w", encoding="utf-8") as out:
    out.write(f"pid={args.pid} duration={args.duration} interval={args.interval}\n")
    while time.monotonic() - starts < args.duration:
        if not os.path.exists(f"/proc/{args.pid}"):
            break
        cmd = ["gdb", "-q", "-batch", "-nx", "-ex", f"attach {args.pid}",
               "-ex", "set pagination off", "-ex", "thread apply all bt 12",
               "-ex", "detach", "-ex", "quit"]
        try:
            p = subprocess.run(cmd, text=True, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, timeout=8)
        except Exception as e:
            out.write(f"SAMPLER_ERROR {e}\n")
            break
        text = p.stdout
        out.write(f"--- sample {time.time():.6f} ---\n{text}\n")
        for line in text.splitlines():
            line = line.strip()
            if line.startswith("#"):
                parts = line.split(None, 2)
                if len(parts) >= 3 and parts[0].startswith("#"):
                    fn = (parts[3] if len(parts) >= 4 and parts[2] == "in" else parts[2]).split("(", 1)[0]
                    if fn and fn not in ("??", "inlined by"):
                        counts[fn] += 1
        out.flush()
        time.sleep(args.interval)
    out.write("--- aggregate function samples ---\n")
    for fn, count in counts.most_common():
        out.write(f"{count}\t{fn}\n")
print(f"wrote {args.output}; samples={sum(counts.values())}")
