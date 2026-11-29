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

### 5. Updates by hand, prompted by Dependabot alerts

No Dependabot version-update pull requests: they would bypass Linear and
OpenSpec, as the security-update pull requests would. Dependabot alerts,
already on, cover GitHub Actions and report a pinned action with a known
advisory; that becomes a Linear issue. Upgrades come as their own changes.
Alternative: Dependabot version updates for `github-actions` only (current
pins, but pull requests outside the workflow).

### 6. Applied from the pull request's branch, in a safe order

1. Push the pinned `ci.yml`; CI passes with the same code as before.
2. Apply `permissions.json`, then the selected list at once: GitHub only
   accepts the list once `allowed_actions` is `selected` (found in 1.4).
3. Re-run CI on the pull request: all jobs must still pass.
4. Show a tag reference and an action outside the allowlist are refused,
   on a throwaway branch with a test workflow, deleted afterwards.
5. Check CodeQL's default setup still runs, by re-running its analysis.

`main` still has the tag references until the merge, but nothing runs on
`main` without a merge, and there are no other open pull requests.

## Risks / Trade-offs

- [CodeQL's default setup is refused by the SHA requirement] → Step 5
  checks it before the merge. If it fails, set `sha_pinning_required` back
  to `false` and keep the allowlist; record the gap.
- [The pins go stale] → Dependabot alerts report advisories; upgrades are
  their own changes (decision 5).
- [An action's own image or downloads change under a pinned SHA] →
  Accepted; `cargo-deny-action` pins its base image by digest, and the
  others run Node code from the pinned commit.

## Migration Plan

Follow decision 6. Rollback: `PUT …/actions/permissions` with
`allowed_actions: all` and `sha_pinning_required: false`.
