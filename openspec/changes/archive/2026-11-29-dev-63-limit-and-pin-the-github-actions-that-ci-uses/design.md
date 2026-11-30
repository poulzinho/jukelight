## Context

`ci.yml` uses seven actions, all by a major-version tag:

| Action | Tag | Kind | Calls |
|---|---|---|---|
| `actions/checkout` | v4 | node20 | – |
| `actions/setup-node` | v4 | node20 | – |
| `actions/upload-artifact` | v4 | node20 | – |
| `docker/setup-buildx-action` | v3 | node20 | – |
| `docker/build-push-action` | v6 | node20 | – |
| `actions-rust-lang/setup-rust-toolchain` | v1 | composite | `Swatinem/rust-cache`, already pinned to a SHA |
| `EmbarkStudios/cargo-deny-action` | v2 | Docker | its Dockerfile pins the base image by digest |

CodeQL runs as GitHub's default setup (GitHub-owned actions, no workflow
file in the repository). GitHub's API has three settings for this:
`allowed_actions` (`all`, `local_only` or `selected`), the selected list
(`github_owned_allowed`, `verified_allowed`, `patterns_allowed`) and
`sha_pinning_required`. GitHub's documentation doesn't say whether the SHA
requirement applies to the default setup's workflows.

## Goals / Non-Goals

**Goals:**
- CI runs only code the repository has chosen, by commit.
- GitHub itself refuses anything else, so a mistake fails loudly.

**Non-Goals:**
- Upgrading actions, Dependabot version updates, pinning images inside
  actions.

## Decisions

### 1. Pin to the SHA each tag points to today

Each `uses:` becomes `owner/repo@<40-character SHA> # vX.Y.Z`, where the
SHA is the commit the current tag resolves to and the comment names the
exact release at that commit. CI runs the same code as before, so this
change can't break a job by itself. Alternative: pin the latest releases
(a major upgrade for most actions, out of scope).

### 2. GitHub's own actions plus an explicit allowlist

`allowed_actions: selected` with `github_owned_allowed: true`,
`verified_allowed: false`, and `patterns_allowed` naming the five others:
`docker/setup-buildx-action@*`, `docker/build-push-action@*`,
`actions-rust-lang/setup-rust-toolchain@*`, `Swatinem/rust-cache@*` (called
by the Rust toolchain action) and `EmbarkStudios/cargo-deny-action@*`.
GitHub-owned covers `actions/*` and CodeQL's `github/codeql-action`.
GitHub also allows actions from the owner's own repositories.
Alternatives: allowing all verified creators (wider than needed, and
leaves out the two unverified ones anyway); pinning SHAs in the patterns
too (every update would need a settings change; the SHA requirement below
already covers it).

### 3. GitHub requires full-SHA pins

`sha_pinning_required: true`, so a tag reference fails the run, including
inside composite actions. Alternatives: a script in CI that checks the
pins (it checks only our files, and GitHub's setting already does it, with
a clear error); no enforcement (a later edit could bring a tag back).

### 4. The settings as JSON in `.github/actions-policy/`

`permissions.json` is the body of `PUT /repos/{owner}/{repo}/actions/permissions`
and `selected-actions.json` of `PUT …/actions/permissions/selected-actions`.
Both are reviewed like code, and `CONTRIBUTING.md` gives the two
`gh api` commands, like the ruleset's. They hold no personal data.

### 5. Updates by hand, prompted by a monthly advisory check

Dependabot doesn't raise alerts for actions pinned to a commit SHA, only
for those referenced by version (found in CodeRabbit's review). So a
scheduled workflow, `advisories.yml`, runs
`.github/actions-policy/check-advisories.sh` on the first of each month:
for each pinned action it asks GitHub's advisory database
(`GET /advisories?ecosystem=actions&affects=<action>@<release>`) by the
release in its comment, and fails if any advisory applies, or if an action
has no release comment to check, or if the comment's release tag doesn't
point to the pinned commit (`git ls-remote`), so a stale comment can't
hide an advisory. It reports every affected action. A failed run shows on
the Actions tab. GitHub emails it to the user who created the workflow, or
whoever last changed its schedule or turned it back on, if their Actions
email notifications are on. The fix becomes a Linear issue and a change of its
own. In a public repository GitHub turns off scheduled workflows after 60
days without activity; `CONTRIBUTING.md` says how to notice
(`gh workflow list --all`) and turn it back on. A CI step that fails when
the workflow is off was considered, but needs the `actions: read`
permission in CI for little gain while the repository is active.
Actions that a pinned action calls itself (`Swatinem/rust-cache`) are
pinned by that action and not checked. Alternatives, chosen against by the
owner: Dependabot version updates (current pins, but pull requests from
outside Linear and OpenSpec); a recurring reminder to check by hand.

### 6. Applied from the pull request's branch, in a safe order

1. Push the pinned `ci.yml`; CI passes with the same code as before.
2. Apply `permissions.json`, then the selected list at once: GitHub only
   accepts the list once `allowed_actions` is `selected` (found in 1.4).
   Read both back and compare them with the files; if the list failed,
   apply it again. Save the current settings before applying; if the
   apply can't be finished, put the saved ones back.
3. Re-run CI on the pull request: all jobs must still pass.
4. Show a tag reference and an action outside the allowlist are refused,
   on a throwaway branch with a test workflow, deleted afterwards.
5. Check CodeQL's default setup still runs, by re-running its analysis.

`main` still has the tag references until the merge, but nothing runs on
`main` without a merge, and there are no other open pull requests.

## Risks / Trade-offs

- [CodeQL's default setup is refused by the SHA requirement] → Checked in
  1.6: it analysed all three languages with the requirement on, so no
  fallback was needed.
- [The pins go stale] → The monthly advisory check reports advisories;
  upgrades are their own changes (decision 5).
- [An action's own image or downloads change under a pinned SHA] →
  Accepted; `cargo-deny-action` pins its base image by digest, and the
  others run Node code from the pinned commit.

## Migration Plan

Follow decision 6. After the merge (a step, not a task): run the
Advisories workflow once by hand from `main` (`gh workflow run
advisories.yml`). Rollback for this first apply (the settings saved before it): `PUT …/actions/permissions` with
`allowed_actions: all` and `sha_pinning_required: false`.
