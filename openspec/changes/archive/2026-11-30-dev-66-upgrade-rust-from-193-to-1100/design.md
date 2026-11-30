## Context

A trial run with Rust 1.100.1 (before this change): `cargo fmt` reports
nothing, all 402 tests pass, and the only problems are new clippy lints
(`duration_suboptimal_units`, `assert_is_empty`) and a new Cargo warning
that the seven `[workspace.dependencies]` entries are unused. The Docker
Hub image `rust:1.100-slim-trixie` exists. CI installs the version in
`rust-toolchain.toml` and runs `clippy -D warnings`; since DEV-65 it sets
`rustflags: ""` and `build-warnings: ""` on the Rust toolchain action.

## Goals / Non-Goals

**Goals:**
- One Rust version, 1.100, for local builds, CI and the Docker image.
- No warnings, and no lint switched off to get there.

**Non-Goals:**
- Dependency upgrades, a new edition, new lint settings.

## Decisions

### 1. Pin the minor version, 1.100

`channel = "1.100"` follows the 1.100.x patch releases, as `1.93` did, and
the Docker image uses the matching `rust:1.100-slim-trixie` tag (there's
no tag for the patch version). `rust-version` moves to 1.100 too, so Cargo
refuses an older toolchain clearly. Alternatives: `stable` (builds would
change without a pull request); pinning `1.100.1` (patch fixes would need
a change each).

### 2. Fix the lints, don't allow them

The new lints flag readability only: `Duration::from_secs(90 * 60)`
becomes `Duration::from_mins(90)`, and `assert_eq!(x.len(), 0)`-style
checks become `assert!(x.is_empty())`. The values don't change, and the
existing tests show it. Alternative: `allow` the lints in
`[workspace.lints.clippy]` (keeps code the project's own linter now
flags).

### 3. Crates use the workspace dependencies

Each crate writes `jukelight-domain.workspace = true` instead of its own
`{ version, path }`, so a crate's path is written once, in the root
`Cargo.toml`. Alternative: delete `[workspace.dependencies]` (silences the
warning, but keeps seven copies of each path).

### 4. CI denies warnings through Cargo

Drop `build-warnings: ""`: the Rust toolchain action's default sets
`CARGO_BUILD_WARNINGS=deny`, which Cargo reads from 1.97, so `cargo build`
and `cargo test` fail on a warning too, not only clippy. `rustflags: ""`
stays, so `RUSTFLAGS` doesn't change and the build cache stays valid.
Alternative: keep only `clippy -D warnings` (warnings in a build or test
pass unnoticed outside clippy's run).

## Risks / Trade-offs

- [The Docker build or a dependency fails on 1.100] → CI builds the image;
  the trial run built and tested the workspace.
- [A contributor's older toolchain] → `rust-toolchain.toml` makes rustup
  install 1.100; `rust-version` gives a clear error otherwise.

## Migration Plan

One pull request. Rollback: revert it.
