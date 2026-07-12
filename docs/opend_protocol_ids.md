# OpenD Protocol IDs

This is the canonical protocol mapping document. Canonical Rust IDs are defined in `src/opend/protocol_ids.rs` and guarded by `tests/opend_protocol_mapping_tests.rs`. The full Proto baseline and hash manifest are documented in `docs/moomoo-proto-baseline.md` and `docs/moomoo-proto-sha256.txt`.

Phase 297 updated the official proto baseline from the official npm package:

```text
package: moomoo-api@10.8.6808
source: https://registry.npmjs.org/moomoo-api/-/moomoo-api-10.8.6808.tgz
npm shasum: 4a8492946dc892b779e91bdb1f7f28a596ee96bf
tarball sha256: 90031017478a2c38281d496c63e43267d01b1c4e2b1a3c43089b2deef9060116
download date: 2026-07-10
license/provenance: official moomoo-api npm package distribution
```

Phase 297 first installed the minimal protocol-3416 dependency closure. Phase 298 validated and installed the complete 165-file official package filename set. See the canonical baseline manifest for the full audit and local customization classification.

## Quote request/response protocols

| Protocol | ID | Source |
|---|---:|---|
| InitConnect | 1001 | existing official baseline |
| Qot_Sub | 3001 | existing official baseline |
| Qot_GetBasicQot | 3004 | existing official baseline |
| Qot_GetRT | 3008 | existing official baseline |
| Qot_GetTicker | 3010 | existing official baseline |
| Qot_GetOrderBook | 3012 | existing official baseline |
| Qot_RequestHistoryKL | 3103 | existing official baseline |
| Qot_GetKL | 3006 | existing official baseline |
| Qot_GetSecuritySnapshot | 3203 | existing official baseline |
| Qot_GetUserSecurity | 3213 | existing official baseline |
| Qot_ModifyUserSecurity | 3214 | existing official baseline |
| Qot_GetUserSecurityGroup | 3222 | existing official baseline |
| Qot_GetMarketState | 3223 | existing official baseline |
| Qot_GetPeriodChangeRank | 3416 | moomoo-api@10.8.6808 |

## Phase 297 period-rank scope

Only this rank surface is enabled:

```text
US 5-minute gainers Top 50
Protocol: Qot_GetPeriodChangeRank / 3416
PeriodType: PeriodType_5Min
SortDir: SortDir_Descending
count: 50
offset: 0
```

Unsupported in Phase 297:

```text
15m rank
1h / 60m rank
Losers
HK / CN rank
custom rolling rank calculations
```
