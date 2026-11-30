## 1. The upgrade (one pull request, DEV-66)

- [x] 1.1 Pin Rust 1.100 in `rust-toolchain.toml`, `rust-version`, the Dockerfile and the README (decision 1)
- [x] 1.2 Fix every new clippy finding in the code (decision 2); `cargo clippy --workspace --all-targets -- -D warnings` passes, with no lint allowed, and the tests still pass (clippy --fix applied 11 suggestions: `Duration::from_mins`, `map_or_default`, `assert_ne!`; one generated assertion rewritten as `Vec::<PlayerEvent>::new()`; 402 tests pass)
- [x] 1.3 Use `[workspace.dependencies]` from the crates (decision 3); Cargo reports no warnings
- [x] 1.4 Drop `build-warnings: ""` in `ci.yml` (decision 4)
- [x] 1.5 Open the pull request; every CI job passes, including the Docker image and the end-to-end screenshots, and the Rust job shows `CARGO_BUILD_WARNINGS=deny` (done: all 10 checks pass on rustc 1.100.1; the Rust job's steps run with `CARGO_BUILD_WARNINGS: deny`)
- [x] 1.6 Verify: CodeRabbit's review handled (done: no CodeRabbit findings, merge risk minimal; approved by the owner)
