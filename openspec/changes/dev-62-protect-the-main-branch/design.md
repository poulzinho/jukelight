## Context

GitHub offers two ways to protect a branch: classic branch protection and
rulesets. Rulesets are the newer one: several can apply at once, they can
be exported and imported as JSON, and anyone with read access can see the
rules that apply. Both are free for public repositories.

The repository has one workflow, `ci.yml`, run on every pull request and
on each push to `main`. Its five jobs report these check names:
`Rust (fmt, clippy, tests, deny)`, `Kiosk (lint, typecheck, tests)`,
`Shell (shellcheck)`, `End to end (screenshots, landscape and portrait)`
and `Docker image (build only)`. CodeQL (default setup) and CodeRabbit
report their own checks.

All recent pull requests into `main` were squash-merged, and the
repository deletes merged branches. A `gh stack` merges its layers into
each other's branches and only the bottom layer into `main`.

## Goals / Non-Goals

**Goals:**
- `main` changes only through a pull request whose CI passes.
- The rules live in the repository, so they are reviewed and repeatable.

**Non-Goals:**
- Required approvals, code owners, signed commits.
- Rules for branches other than `main`.

## Decisions

### 1. A ruleset, not classic branch protection

Rulesets are GitHub's current mechanism, show the active rules to everyone
and round-trip as JSON (decision 5). Alternative: classic branch
protection, which works but can't be exported, and only one set of rules
can apply to a branch.

### 2. A pull request with no required approvals

The `pull_request` rule with `required_approving_review_count: 0`: every
change goes through a pull request, so CI and CodeRabbit see it, but no
approval is needed. With one maintainer, a required approval would block
every merge, because GitHub doesn't let authors approve their own pull
requests. CodeRabbit's review stays advisory, as today. Alternative: one
required approval, worth it once there are other maintainers.

### 3. The five CI jobs as required checks, not strict

`required_status_checks` lists the five `ci.yml` jobs, from the GitHub
Actions app. They run on every pull request (no path filters), so a
required check is never left waiting. Not strict: a branch doesn't have to
be up to date with `main` before merging, because CI runs again on `main`
after each merge, and strict mode would make each layer of a stack wait
for another CI run. CodeQL and CodeRabbit are not required: CodeQL reports
its findings as alerts, and CodeRabbit's review is advisory. Alternatives:
strict mode (more CI runs, little gain with one maintainer); requiring
CodeQL too (a second gate for what alerts already show).

### 4. Squash merges, linear history, no force pushes or deletion

`allowed_merge_methods: ["squash"]` and `required_linear_history` match how
pull requests are already merged: one commit per change on `main`, titled
like the pull request. `non_fast_forward` blocks force pushes and
`deletion` blocks deleting `main`. The repository's own merge buttons stay
as they are, so the layers of a stack can still be merged into each other
as before. Alternative: turning off merge commits and rebasing for the
whole repository, which would also affect stack branches.

### 5. The ruleset as JSON in `.github/rulesets/main.json`

The file holds the body of GitHub's "create a ruleset" API call. It is
applied with `gh api --method POST repos/{owner}/{repo}/rulesets --input
.github/rulesets/main.json`, and updated later with `--method PUT` on
`rulesets/<id>`. GitHub's ruleset import accepts the same format. The
file names the default branch (`~DEFAULT_BRANCH`), not `main`, and has no
IDs other than the GitHub Actions app's public ID (15368), so it holds no
personal data. Alternatives: setting it by hand in the settings page (not
reviewed or repeatable); Terraform or a GitHub app (too much for one
ruleset).

### 6. Admins may bypass only when merging a pull request

The repository admin role is a bypass actor with `bypass_mode:
"pull_request"`: the owner can still merge a pull request whose checks
are stuck, for example the known flaky test (DEV-47), but can't push to
`main` directly. GitHub records each bypass. Alternatives: no bypass (a
stuck check would mean turning the ruleset off); bypass always (direct
pushes would still be possible, which is the gap this change closes).

## Risks / Trade-offs

- [A CI job is renamed and its required check never reports] → The names
  in `main.json` must change with `ci.yml`; `check-main.sh` fails in CI
  when they differ, reading `ci.yml` with `yq` so the names are the ones
  GitHub parses.
- [The pull request that renames a job can't merge, because the live
  ruleset still requires the old name] → Apply its `main.json` with
  `--method PUT` just before merging it; the recorded admin bypass is the
  fallback. `CONTRIBUTING.md` gives the order.
- [The direct-push test lands a commit on `main` if the rules aren't
  active] → Push only after GitHub lists the rules for `main`; if the push
  is accepted, undo it at once with `--force-with-lease`, so `main` is
  rewritten only while the test commit is still on top; otherwise leave it:
  the test commit is empty and changes no file.
- [A rename is abandoned after its `main.json` was applied] → Apply
  `main.json` from `main` again, so the required checks match the jobs
  that still run.
- [The flaky test blocks a merge] → Re-run the job, or the owner bypasses
  (decision 6).
- [The JSON file and the live ruleset drift apart] → The file is the
  source; after changing it, apply it again with `--method PUT`.

## Migration Plan

Merge the pull request first, while `main` is still unprotected, then
apply the ruleset from `main`. Rollback: set the ruleset's enforcement to
`disabled`, or delete it, in the settings page or with `gh api`.
