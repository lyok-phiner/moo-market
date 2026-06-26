# Phase NNN: <Short Title>

## Classification: `<ACCEPTED | RESOLVED | PARTIAL | NEEDS FIX | BLOCKED>`

## 1. Pre-flight `git status --short`

```
<insert output>
```

## 2. Baseline commit hash

`<hash>` — `<commit message>`

## 3. `code/AGENTS.md` was read

✅ Read and followed.

## 4. Files changed/added

| File | Change |
|---|---|
| ... | ... |

## 5. Official-source verification

If this phase touched OpenD protocol IDs, fields, or API behavior, document the verified source and confirmed values here.

If no protocol/API changes were involved, write "Not applicable."

## 6. Runtime verification

### Normal session

```
<GetStatus output>
```

### Diagnostic force-fail session (if applicable)

```
<GetStatus output>
```

### K-line verification

| Symbol | Period | Result |
|---|---|---|
| ... | ... | ... |

## 7. Quality gate results

| Gate | Result |
|---|---|
| `cargo fmt --check` | ✅ |
| `cargo check` | ✅ |
| `cargo test` | ✅ N tests passed |
| `cargo check --examples` | ✅ |
| `cargo check --bins` | ✅ |
| `cargo clippy --all-targets --all-features -- -D warnings` | ✅ |
| `cargo tree -e normal \| grep -Ei "iced\|wgpu\|winit"` | ✅ No GUI deps |

## 8. No-GUI confirmation

✅ Confirmed.

## 9. No local market-data calculation confirmation

✅ Confirmed.

## 10. No polling/retry-loop confirmation

✅ Confirmed.

## 11. Known remaining risks

<list or "None">

## 12. Actual commit hash

`<hash>` — `<commit message>`

## 13. Final `git status --short`

```
<insert output>
```
