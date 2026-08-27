# Moomoo Proto Baseline

This is the canonical repository manifest for the installed official Moomoo/OpenD Proto baseline.

## Validated baseline

```text
official package: moomoo-api
package version: 10.8.6808
source: https://registry.npmjs.org/moomoo-api/-/moomoo-api-10.8.6808.tgz
archive SHA-256: 90031017478a2c38281d496c63e43267d01b1c4e2b1a3c43089b2deef9060116
npm shasum: 4a8492946dc892b779e91bdb1f7f28a596ee96bf
installation/validation date: 2026-07-10
proto file count: 165
full SHA-256 manifest: docs/moomoo-proto-sha256.txt
committed generated Rust SHA-256 manifest: docs/moomoo-generated-rust-sha256.txt

The 28 prost-generated Rust files under `generated/` are reviewed build inputs. `build.rs` copies them byte-for-byte to Cargo `OUT_DIR`; ordinary release builds do not invoke `protoc` or `prost-build`. Any source proto update must regenerate these files with the pinned dependency/toolchain inputs and update both hash manifests in the same reviewed change.
validated project baseline commit: 6795a8b0ad2e55f03fdee8c2d7f621a77bac560c
```

The Phase 298 starting capture found 113 committed files. The official package cache retained from Phase 297 contained 165 files and proved 52 official files were absent. Those missing files were installed without replacing the 113 existing files. The final directory has the complete official filename set, no extra files, and no unresolved imports.

Of the pre-existing files, 108 match the package byte-for-byte. Five retain earlier repository changes and are classified as intentional local compatibility/documentation customizations:

```text
Qot_Common.proto
Qot_OptionScreen.proto
Qot_Sub.proto
Qot_UpdateBasicQot.proto
Qot_WarrantScreen.proto
```

## Critical protocol presence

All required critical files are present:

```text
Common.proto
Qot_Common.proto
Qot_GetPeriodChangeRank.proto
Qot_GetBasicQot.proto
Qot_Sub.proto
Qot_UpdateBasicQot.proto
Qot_GetOrderBook.proto
Qot_GetTicker.proto
Qot_GetRT.proto
Qot_UpdateRT.proto
Qot_GetKL.proto
Qot_UpdateKL.proto
```

Protocol `3416` (`Qot_GetPeriodChangeRank`) compiles and was accepted at runtime by OpenD. The canonical protocol mapping document is `docs/opend_protocol_ids.md`.

## OpenD compatibility

```text
OpenD executable: <local install path on the baseline capture machine>
executable version output: 10.8.6818 (20260703111500)
InitConnect server_version: 10.8
InitConnect raw_proto_version: 1008
protocol 3416: accepted, 50 entries returned
BasicQuote Live-First probe: accepted
unknown protocol warning: none observed
```

OpenD and the Proto package patch numbers differ. Runtime/build validation demonstrates compatibility; identical patch numbers are not required by this project.

## Validation rule

Before declaring an official protocol missing, inspect the current `proto/` directory, this manifest, `docs/opend_protocol_ids.md`, Git history, the installed OpenD version, and the current official package/documentation.
