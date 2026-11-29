## 1. The rule (one pull request, DEV-64)

- [x] 1.1 `openspec/config.yaml`: in the workflow, sync and archive in the change's own pull request once it is approved, then merge, with a separate archive pull request only as the fallback; in the task rules, every task finishes before the merge, including repository settings applied from the pull request's branch; validate with `openspec validate --all`
- [x] 1.2 `CONTRIBUTING.md`: the same in the Archive step
- [x] 1.3 Verify: CI green and CodeRabbit's review handled; then, once approved, sync and archive in this pull request (done: CI green, no CodeRabbit findings; approved by the owner, then archived here)
