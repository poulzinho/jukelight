## Context

`openspec/config.yaml` says every change follows propose -> apply ->
verify -> archive, but not when the archive happens or in which pull
request. `CONTRIBUTING.md` lists the four steps the same way. `main` only
changes through a pull request (DEV-62), so an archive done after the merge
always costs a second pull request and CI run.

## Goals / Non-Goals

**Goals:**
- One pull request per change (or per stack), carrying its archive.
- Review findings can become tasks until the owner approves.

**Non-Goals:**
- A check in CI that a merged pull request was archived.

## Decisions

### 1. Archive after approval, in the same pull request

Sync and archive when the owner has approved the pull request, push, wait
for CI, then merge. Alternatives: archive as the last apply step, before
review (findings would then need a new change, although the work isn't
merged); archive after the merge (a second pull request, as with #56).

### 2. Every task finishes before the merge

Tasks that touch repository settings are done from the pull request's
branch while it is open. For DEV-62, applying the ruleset first would have
made merging #55 itself the proof that a green pull request still merges.
Alternative: allow post-merge tasks and archive in a follow-up (rejected,
see decision 1).

### 3. The rule in both files

`openspec/config.yaml` guides the agent and CodeRabbit; `CONTRIBUTING.md`
guides contributors. Both say the same, in plain words.

## Risks / Trade-offs

- [A setting can only be checked once merged] → Name it in the tasks as a
  check run on `main` after the merge, outside the change; it doesn't hold
  the archive back.
