## 1. Update Vite (one pull request, DEV-75)

- [x] 1.1 Update the kiosk's Vite to 8.4.6 (`package.json` asks for `^8.4.6`), and check that `npm audit` reports no Vite advisory (done: the lock file changes only Vite and its own dependencies; `npm audit` still reports `parse5`, a dependency of the tests' jsdom, outside this change)
- [x] 1.2 Check that lint, types, unit tests and the build pass, and that the e2e screenshots pass against the backend (done: 149 unit tests; 102 e2e tests pass, 4 portrait-only tests skipped in landscape as before)
- [ ] 1.3 Open the pull request; every CI job passes, and Dependabot's alert closes after the merge
- [ ] 1.4 Verify: the review handled, approved by the owner
