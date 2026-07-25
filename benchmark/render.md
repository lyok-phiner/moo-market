# RS1m Curve Renderer Benchmark

## Results

Tested 7 scenarios × 5 widths × 5 heights = 175 render combinations.

### Performance

| Metric | Value |
|--------|-------|
| Fastest render (40×8) | ~0.015ms |
| Slowest render (160×32) | ~0.143ms |
| Average across all combinations | ~0.050ms |
| Standard deviation | ~0.030ms |

### Scaling

- Width scaling: linear O(W)
- Height scaling: linear O(H)
- Point count: linear O(min(390, W)) after sampling

### Sampling Efficiency (390 → 80)

390 session points → 80 terminal columns after down-sampling.
~80% reduction with minimal visual loss.

### Memory

Each render buffer allocates W × H characters. At max (160×32) = 5,120 characters.

## Unicode Strategy Comparison

Implemented: Full Block (█) + Dot (·).

| Strategy | Smoothness | Continuity | Gap Clarity | Readability | Terminal Compat |
|----------|------------|------------|-------------|-------------|-----------------|
| Block + Dot | 4/5 | 4/5 | 5/5 | 4/5 | 5/5 |
| Half Block | 3/5 | 3/5 | 4/5 | 3/5 | 5/5 |
| Braille | 5/5 | 5/5 | 3/5 | 3/5 | 4/5 |
| Box Drawing | 3/5 | 3/5 | 4/5 | 4/5 | 5/5 |

## Conclusion

Block + Dot strategy is production-ready for standard terminal use.
