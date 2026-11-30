# DEV-63: Limit and pin the GitHub Actions that CI uses

## Why

The repository lets workflows run any action from anyone, and CI refers to
each action by a tag such as `@v4`. A tag can be moved: if an action's
owner is compromised, the next CI run picks up the new code. CI only gets a
read-only token, but it runs on every pull request, and its results gate
merges into `main` (DEV-62).

## What Changes

- Pin every action in `.github/workflows/ci.yml` to the full commit SHA its
  tag points to today, with the version as a comment
  (`@<sha> # v4.3.1`). The code CI runs doesn't change.
- Limit Actions to GitHub's own actions plus an allowlist of the others,
  and make GitHub refuse any action that isn't pinned to a full SHA.
- Keep both settings in the repository as JSON, in `.github/actions-policy/`
  (not `.github/actions/`, which usually holds a repository's own actions),
  applied with `gh api` like the ruleset.
- A monthly Advisories workflow that asks GitHub's advisory database about
  each pinned action, because Dependabot doesn't raise alerts for actions
  pinned to a SHA.
- `CONTRIBUTING.md`: how to add or update an action.

Non-goals:
- Upgrading actions to newer major versions (several are behind; for
  example `actions/checkout` v4 against v7). That changes what CI runs,
  so it needs its own change.
- Dependabot version-update pull requests: they would come from outside
  Linear and OpenSpec.
- Pinning the container images that actions use inside.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: the change hardens CI and repository settings, not requirements.
The change sets `skip_specs: true`.

## Impact

- `.github/workflows/ci.yml`: the seven actions pinned; new
  `.github/workflows/advisories.yml` and
  `.github/actions-policy/check-advisories.sh`.
- New `.github/actions-policy/permissions.json` and
  `.github/actions-policy/selected-actions.json`.
- GitHub settings: Actions limited to the allowlist, full-SHA pins
  required. Applied from this pull request's branch before the merge.
- `CONTRIBUTING.md` and `openspec/config.yaml`.
