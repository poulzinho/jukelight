## 1. Pins, settings and documentation (one pull request, DEV-63)

- [x] 1.1 Pin the seven actions in `ci.yml` to the SHA each current tag points to, with the exact release as a comment (decision 1); open the pull request and check CI passes
- [x] 1.2 Add `.github/actions-policy/permissions.json` and `.github/actions-policy/selected-actions.json` (decisions 2 to 4); check both against GitHub's API description
- [x] 1.3 `CONTRIBUTING.md`: how to add or update an action (pin a full SHA with the release as a comment, add a new owner to the allowlist and apply it, how to find a tag's SHA); `openspec/config.yaml`: the rule in the workflow; validate with `openspec validate --all`
- [ ] 1.4 Apply the settings from this branch (decision 6, steps 2 and 3): the permissions, then the selected list; re-run CI on the pull request and check every job passes
- [ ] 1.5 Check the refusals (step 4): on a throwaway branch, a test workflow using an allowed action by tag, and one using an action outside the allowlist by SHA, must both be refused; delete the branch
- [ ] 1.6 Check CodeQL's default setup still runs (step 5); if it is refused, apply the fallback from the design's risks and record it
- [x] 1.8 Found in 1.4: GitHub refuses the selected list (409) while all actions are allowed. Apply `permissions.json` first, then the list; fix the order in `CONTRIBUTING.md` and the design
- [ ] 1.7 Verify: CI green and CodeRabbit's review handled
