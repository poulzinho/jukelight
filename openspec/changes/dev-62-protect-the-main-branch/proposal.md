# DEV-62: Protect the main branch

## Why

`main` has no protection: no ruleset and no classic branch protection.
Anyone with write access can push to it directly, force-push or delete it,
and a pull request can be merged while its checks fail. Jukelight has been
public since DEV-56, and every change already goes through a pull request
with CI and a CodeRabbit review. The branch should enforce that workflow
instead of relying on habit.

## What Changes

- A GitHub ruleset for the default branch (`main`):
  - changes only through a pull request, with no approvals required;
  - the five CI jobs must pass before a merge;
  - squash merges only, and a linear history;
  - no force pushes and no deletion;
  - repository admins may bypass it only when merging a pull request, not
    by pushing directly.
- The ruleset is kept in `.github/rulesets/main.json`, in the format
  GitHub's API and import accept. It is reviewed like code and applied with
  one `gh api` command.
- `CONTRIBUTING.md` and `openspec/config.yaml` say how `main` is protected.

Non-goals:
- Required approvals or code owners: there is one maintainer, and GitHub
  doesn't let you approve your own pull request.
- Rules for other branches, such as the branches of a `gh stack`.
- Signed commits, and required code scanning results (CodeQL already
  reports through its own check and alerts).
- Changes to CI, the code or the specs.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: the change adds a repository setting, not requirements. The change
sets `skip_specs: true`.

## Impact

- New `.github/rulesets/main.json`; `CONTRIBUTING.md` and
  `openspec/config.yaml` updated.
- GitHub settings: a ruleset on `main` (applied by the agent, after the
  owner's approval).
- The merge step: `main` changes only by squash-merging a pull request
  with green checks.
- Roadmap: outside the four steps; it supports all of them.
