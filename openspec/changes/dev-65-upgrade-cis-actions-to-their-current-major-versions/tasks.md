## 1. The upgrades (one pull request, DEV-65)

- [x] 1.1 In `ci.yml` and `advisories.yml`, pin each action to the latest release of its current major version, with the release as a comment (decision 1); set `build-warnings: ""` on the Rust toolchain action (decision 2); `check-advisories.sh` and `check-main.sh` pass locally; the pinning example in `CONTRIBUTING.md` follows
- [ ] 1.2 Open the pull request; every CI job passes, including the end-to-end screenshots, and the Rust job's log shows no `CARGO_BUILD_WARNINGS`
- [ ] 1.3 Verify: CodeRabbit's review handled
