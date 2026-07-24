#!/usr/bin/env python3
"""
RS1m Reference Oracle — independent calculation for Phase 9.A acceptance.
This script does NOT import any production Rust code.
"""

def rs1m(tracked_open, tracked_close, benchmark_open, benchmark_close):
    """Pure RS1m formula: (tracked_close/tracked_open - 1) - (benchmark_close/benchmark_open - 1)"""
    tracked_return = tracked_close / tracked_open - 1.0
    benchmark_return = benchmark_close / benchmark_open - 1.0
    return tracked_return - benchmark_return

# Case A: Simple rising (both up, tracked outperforms)
# tracked 100→101 (+1.0%), benchmark 200→201 (+0.5%)
# RS1m = 0.01 - 0.005 = 0.005
A = rs1m(100, 101, 200, 201)

# Case B: Outperformance (tracked +1%, benchmark +0.5%)
B = rs1m(100, 101, 200, 201)

# Case C: Underperformance (tracked -0.3%, benchmark -0.8%)
# tracked = 100 * (1 - 0.003) = 99.7, benchmark = 200 * (1 - 0.008) = 198.4
# RS1m = (-0.003) - (-0.008) = 0.005
C = rs1m(100, 99.7, 200, 198.4)

# Case D: Equal (both +1%)
# RS1m = 0.01 - 0.01 = 0.0
D = rs1m(100, 101, 200, 202)

# Case E: Flat symbol
# RS1m = 0 - 0.005 = -0.005
E = rs1m(100, 100, 200, 201)

# Case F: Flat benchmark
# RS1m = 0.01 - 0 = 0.01
F = rs1m(100, 101, 200, 200)

import json, sys

fixture = {
    "formula": "(tracked_close/tracked_open - 1) - (benchmark_close/benchmark_open - 1)",
    "cases": [
        {"name": "A_rising", "tracked_open": 100, "tracked_close": 101,
         "benchmark_open": 200, "benchmark_close": 201, "expected": round(A, 12)},
        {"name": "B_outperformance", "tracked_open": 100, "tracked_close": 101,
         "benchmark_open": 200, "benchmark_close": 201, "expected": round(B, 12)},
        {"name": "C_underperformance", "tracked_open": 100, "tracked_close": 99.7,
         "benchmark_open": 200, "benchmark_close": 198.4, "expected": round(C, 12)},
        {"name": "D_equal", "tracked_open": 100, "tracked_close": 101,
         "benchmark_open": 200, "benchmark_close": 202, "expected": round(D, 12)},
        {"name": "E_flat_symbol", "tracked_open": 100, "tracked_close": 100,
         "benchmark_open": 200, "benchmark_close": 201, "expected": round(E, 12)},
        {"name": "F_flat_benchmark", "tracked_open": 100, "tracked_close": 101,
         "benchmark_open": 200, "benchmark_close": 200, "expected": round(F, 12)},
    ]
}

for c in fixture["cases"]:
    print(f"{c['name']}: expected={c['expected']:.12f}")

script_path = sys.argv[0]
fixtures_dir = __file__.replace("scripts/validation/rs1m_reference_oracle.py", "tests/fixtures/rs1m/phase9a/")
with open(fixtures_dir + "reference_values.json", "w") as f:
    json.dump(fixture, f, indent=2)
print(f"\nWrote fixture to {fixtures_dir}reference_values.json")
