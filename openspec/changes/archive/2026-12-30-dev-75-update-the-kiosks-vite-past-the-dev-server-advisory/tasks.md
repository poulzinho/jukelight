## 1. Update Vite (one pull request, DEV-75)

- [x] 1.1 Update the kiosk's Vite to 8.4.6 (`package.json` asks for `^8.4.6`), and check that `npm audit` reports no Vite advisory (done: the lock file changes only Vite and its own dependencies; `npm audit` still reports `parse5`, a dependency of the tests' jsdom, outside this change)
- [x] 1.2 Check that lint, types, unit tests and the build pass, and that the e2e screenshots pass against the backend (done: 149 unit tests; 102 e2e tests pass, 4 portrait-only tests skipped in landscape as before)
- [x] 1.5 Found in CI (1.3): cargo-deny reports serde 1.0.229 as yanked and three serde_json advisories in `Cargo.lock` on `main`; update serde to 1.0.230 and serde_json to 1.0.157, the versions the DEV-6 stack already uses (done: `cargo deny check advisories` ok, the workspace's tests pass)
- [x] 1.3 Open the pull request; every CI job passes, and Dependabot's alert closes after the merge (done: every CI job passes; the alert is checked after the merge)
- [x] 1.4 Verify: the review handled, approved by the owner (done: no review findings, CodeRabbit did not review this pull request; approved by the owner on 2026-12-30)
