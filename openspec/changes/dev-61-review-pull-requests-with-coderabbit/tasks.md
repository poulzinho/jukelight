## 1. CodeRabbit's configuration (one pull request, DEV-61)

- [x] 1.1 Add `.coderabbit.yaml` (decisions 1 to 5): `en-GB`, the `chill` profile, the path instructions taken from `openspec/config.yaml` (as updated in 2.1) and `CONTRIBUTING.md`, the quieter walkthrough, automatic reviews on without drafts, and the path filters; validate it against CodeRabbit's JSON schema
- [ ] 1.2 Open the pull request, trigger `@coderabbitai review`, and check the review follows the configuration (British English, no poem or fortune, no comments on lock files); reply to and resolve its findings through tasks here
- [ ] 1.3 Verify: CI green on the pull request

## 2. The rules CodeRabbit reviews against (same pull request)

- [x] 2.1 Bring `openspec/config.yaml` up to date (decision 6): add the scopes `host` and `music-assistant`; mark SQLite via sqlx and the admin app as planned (DEV-6); name CodeRabbit as the pull request reviewer in the workflow; validate with `openspec validate --all`

## 3. Settings and process (before the merge)

- [x] 3.1 The owner: turn off Copilot's automatic pull request reviews (found: nothing to turn off; the repository has no rulesets, so Copilot never reviewed by itself, and Copilot code review is no longer enabled for the owner's account)
- [ ] 3.2 The agent: update the recorded pull request review process: reply, resolve, then `@coderabbitai review` instead of requesting a Copilot review
