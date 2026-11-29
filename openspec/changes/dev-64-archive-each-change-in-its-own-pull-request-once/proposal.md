# DEV-64: Archive each change in its own pull request, once approved

## Why

DEV-62 needed a second pull request (#56) only to archive the change,
because two of its tasks were planned for after the merge. The project's
rule is that a change is synced and archived in its own pull request, and
only once that pull request is approved and ready to merge. Until then,
review findings can still become tasks in the active change. The rule
isn't written in the repository, so contributors and CodeRabbit's reviews
can't see it.

## What Changes

- `openspec/config.yaml`, the workflow: sync and archive in the change's
  own pull request once it is approved, then merge. A separate pull request
  only to archive is the fallback for a pull request merged unarchived by
  mistake.
- `openspec/config.yaml`, the task rules: every task finishes before the
  merge, including repository settings, which are applied from the pull
  request's branch.
- `CONTRIBUTING.md`: the same in the Archive step.

Non-goals:
- Changing archived changes, or undoing PR #56.
- Automating the archive.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: the change writes down workflow rules, not requirements. The change
sets `skip_specs: true`.

## Impact

- `openspec/config.yaml` and `CONTRIBUTING.md`.
- CodeRabbit reviews against these rules, since its path instructions for
  `openspec/**` ask it to check changes against the project's workflow.
