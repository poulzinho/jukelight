## 1. The ruleset and its documentation (one pull request, DEV-62)

- [x] 1.1 Add `.github/rulesets/main.json` (decisions 2 to 6): the default branch, a pull request with no required approvals, the five `ci.yml` jobs as required checks (not strict), squash merges only, linear history, no force pushes or deletion, and admins bypassing only through a pull request; check the JSON is valid and the check names match `ci.yml`
- [x] 1.2 Say how `main` is protected in `CONTRIBUTING.md` (pull request, green checks, squash merge; keep `main.json` in step with the CI job names; how to apply it) and in the workflow of `openspec/config.yaml`; validate with `openspec validate --all`
- [x] 1.4 Found in CodeRabbit's review: nothing checks `main.json`, so a renamed CI job would block every merge unnoticed. Test first: add `.github/rulesets/check-main.sh` (POSIX sh, `jq`), which fails when the required checks don't match the jobs in `ci.yml` or a rule from decisions 2 to 6 is missing; show it fails on a broken copy, then passes; run it and shellcheck it in CI's Shell job
- [ ] 1.3 Verify: CI green and CodeRabbit's review handled on the pull request

## 2. Apply and check (after the merge, with the owner's approval)

- [ ] 2.1 Apply the ruleset from `main` with `gh api --method POST …/rulesets --input .github/rulesets/main.json`; check `gh api repos/{owner}/{repo}/rules/branches/main` lists the rules
- [ ] 2.2 Check a direct push to `main` is refused (an empty commit, then reset the local branch)
