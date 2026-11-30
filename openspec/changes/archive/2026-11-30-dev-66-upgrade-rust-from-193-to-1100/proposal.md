# DEV-66: Upgrade Rust from 1.93 to 1.100

## Why

Jukelight builds with Rust 1.93; the current stable is 1.100.1, seven
releases on. Staying close to stable keeps the dependencies' minimum Rust
versions within reach and brings compiler and clippy improvements. Rust
1.97 also lets Cargo deny warnings itself (`build.warnings`), which DEV-65
had to switch off while CI was on 1.93.

## What Changes

- Rust 1.100 everywhere it is pinned: `rust-toolchain.toml`, the
  workspace's `rust-version`, the Dockerfile (`rust:1.100-slim-trixie`),
  and the README's badge and requirements.
- Fix the code that new clippy lints flag (`duration_suboptimal_units`,
  `assert_is_empty`), without allowing the lints. Behaviour doesn't change.
- The crates take their sibling crates from `[workspace.dependencies]`
  (`jukelight-domain.workspace = true`), so each path is written once;
  Cargo now warns that the table is unused.
- CI: drop `build-warnings: ""`, so the Rust toolchain action's default
  (`CARGO_BUILD_WARNINGS=deny`) denies warnings in builds and tests too.

Non-goals:
- Dependency upgrades beyond what 1.100 needs.
- New lints or a new edition (the workspace stays on edition 2024).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: the toolchain changes, not the behaviour. The change sets
`skip_specs: true`.

## Impact

- `rust-toolchain.toml`, `Cargo.toml` and each crate's `Cargo.toml`,
  `Dockerfile`, `README.md`, `.github/workflows/ci.yml`.
- A few lines of Rust where the new lints apply.
- Contributors need Rust 1.100 (rustup installs it from
  `rust-toolchain.toml`).
