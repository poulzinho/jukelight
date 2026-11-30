# DEV-65: Upgrade CI's actions to their current major versions

## Why

DEV-63 pinned CI's actions to the commits they already used, so CI ran the
same code. Six of the seven are one to three major versions behind, and
the five JavaScript ones still run on Node 20, which GitHub is phasing out
on its runners. Upgrades get bug and security fixes only on current major
versions.

## What Changes

- In `ci.yml` and `advisories.yml`, pin each action to the latest release
  of its current major version, with the release as a comment:
  - `actions/checkout` v4.4.0 → v7.0.1
  - `actions/setup-node` v4.4.0 → v7.1.0
  - `actions/upload-artifact` v4.6.2 → v7.0.2
  - `docker/setup-buildx-action` v3.12.0 → v4.4.1
  - `docker/build-push-action` v6.19.2 → v7.4.0
  - `actions-rust-lang/setup-rust-toolchain` v1.17.0 → v2.0.1
  - `EmbarkStudios/cargo-deny-action` stays at v2.1.5 (current).
- The Rust toolchain action v2 denies warnings through a Cargo setting
  (`CARGO_BUILD_WARNINGS`) by default. Set `build-warnings: ""`, so CI's
  warning rules stay as they are: `clippy -D warnings` denies them.

Non-goals:
- Upgrading Rust (1.93, `rust-toolchain.toml`) or Node (24).
- Changing what CI checks.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: CI only. The change sets `skip_specs: true`.

## Impact

- `.github/workflows/ci.yml` and `.github/workflows/advisories.yml`.
- No settings change: every upgraded action, and `Swatinem/rust-cache`
  v2.9.3 that the Rust toolchain action now calls, is already allowed.
