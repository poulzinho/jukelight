# Contributing

Thanks for your interest in Jukelight. Bug reports, ideas and pull requests
are welcome. Please read this first: the project has a few rules that keep
it safe to publish.

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md).

## Ask before you build

For anything bigger than a small fix, open an issue first (the bug report and
feature request forms ask for what's needed) and describe what you'd like
to change and why. Jukelight is tested on one reference setup
(see [docs/reference-setup.md](docs/reference-setup.md)); say if yours is
different.

## How changes are made

Every change follows the [OpenSpec](https://github.com/Fission-AI/OpenSpec)
workflow, in `openspec/`:

1. **Propose:** a change folder in `openspec/changes/` with the proposal
   (why), the delta specs (what the system must do, as WHEN/THEN scenarios),
   the design (how, with the alternatives considered) and the tasks.
2. **Apply:** work through the tasks, test first: each scenario becomes a
   failing test, then the code that makes it pass.
3. **Verify:** check the code against the specs, design and tasks.
4. **Archive:** once the pull request is approved, merge the delta specs
   into `openspec/specs/` and move the change to `openspec/changes/archive/`,
   in the same pull request. Then it can be merged. Every task finishes
   before this, so no second pull request is needed.

Feedback during review becomes a task in the change first, then a fix.

## Before you open a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web/kiosk && npm ci && npm run lint && npm run typecheck && npm test
```

For kiosk changes, also run the end-to-end screenshots (see the README) and
look at them in landscape and portrait.

Commits and pull request titles use conventional commits:
`type(scope): what the change does`, for example
`fix(kiosk): keep the title's letters inside its room`.

## How `main` is protected

`main` changes only through a pull request:

- the five CI jobs must pass before it can be merged (an admin can bypass
  this when merging a pull request, for example past a flaky test; GitHub
  records each bypass);
- pull requests are squash-merged, so `main` keeps one commit per change;
- force pushes to `main`, and deleting it, are blocked.

CodeRabbit reviews each pull request; its review is advisory, and no
approval is required.

The rules are a GitHub ruleset, kept in
[`.github/rulesets/main.json`](.github/rulesets/main.json). Its required
checks must be the jobs in `.github/workflows/ci.yml`, by name.
`.github/rulesets/check-main.sh` checks this, and the other rules, in CI; to
run it locally you need `yq` and `jq`.

Maintainers apply the file with:

```sh
gh api --method POST repos/{owner}/{repo}/rulesets --input .github/rulesets/main.json
```

and update an existing ruleset with `--method PUT` on
`repos/{owner}/{repo}/rulesets/<id>`.

**Renaming a CI job:** rename its check in `main.json` in the same pull
request. The live ruleset still requires the old name, so that pull request
can't be merged as it is. Just before merging it, a maintainer checks that
the renamed check is the only change to `main.json`, then applies it with
`--method PUT`; then the new name is required, and the pull
request's checks report it. Other open pull requests need their branch
updated to report the new name. If that isn't possible, an admin can merge
the pull request by bypassing the rules, which GitHub records, then apply
`main.json`. If the rename is abandoned after its `main.json` was applied,
apply `main.json` from `main` again with `--method PUT`, so the required
checks match the jobs that still run.

## Adding or updating an action

Workflows may use only GitHub's own actions and the actions listed in
[`.github/actions-policy/selected-actions.json`](.github/actions-policy/selected-actions.json),
and each one must be pinned to a full commit SHA. GitHub refuses any other
run.

- **Pin** each action to the commit of the release you want, with the
  release as a comment:

  ```yaml
  - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
  ```

  Find a release's commit with
  `git ls-remote --tags https://github.com/OWNER/REPO.git vX.Y.Z 'vX.Y.Z^{}'`.
  For an annotated tag it prints two lines: take the one ending in `^{}`,
  which is the commit; the other is the tag object.
- **A new owner** goes on the allowlist: add `OWNER/REPO@*` to
  `selected-actions.json`. Actions that the new action calls itself must be
  allowed too. A maintainer applies the file from the pull request's branch
  before it is merged.
- **Updating** an action is a change of its own: new SHA, new comment, and
  CI must pass. Dependabot doesn't raise alerts for actions pinned to a SHA,
  so the Advisories workflow asks GitHub's advisory database about each
  pinned action, by the release in its comment, once a month. It also fails
  when a comment's release tag doesn't point to the pinned commit. A failed
  run shows on the repository's Actions tab. GitHub emails it to the user
  who created the workflow, or, after that, to whoever last changed its
  schedule or last turned it back on, if their Actions email notifications
  are on (GitHub's Settings → Notifications → Actions). The
  fix becomes a Linear issue. Run the check by hand with
  `.github/actions-policy/check-advisories.sh`.
- **The schedule can stop:** in a public repository, GitHub turns off
  scheduled workflows after 60 days without activity. `gh workflow list
  --all` then shows Advisories as `disabled_inactivity`; turn it back on
  with `gh workflow enable advisories.yml` (or "Enable workflow" on the
  Actions tab), and run it once with `gh workflow run advisories.yml`.

Maintainers apply the settings in this order (GitHub only accepts the list
once Actions is limited to selected actions). First save the current
settings, so the apply can be undone:

```sh
gh api repos/{owner}/{repo}/actions/permissions --jq '{enabled, allowed_actions, sha_pinning_required}' > /tmp/actions-permissions.before.json
gh api repos/{owner}/{repo}/actions/permissions/selected-actions > /tmp/selected-actions.before.json  # fails while all actions are allowed; that's fine
gh api --method PUT repos/{owner}/{repo}/actions/permissions --input .github/actions-policy/permissions.json
gh api --method PUT repos/{owner}/{repo}/actions/permissions/selected-actions --input .github/actions-policy/selected-actions.json
```

Both `PUT` commands must succeed. Then read the settings back with
`gh api repos/{owner}/{repo}/actions/permissions` and
`gh api repos/{owner}/{repo}/actions/permissions/selected-actions`, and
compare them with the files. If the second command failed, run it again.
If the apply can't be finished, put the saved settings back, the list first
if it was saved:

```sh
gh api --method PUT repos/{owner}/{repo}/actions/permissions/selected-actions --input /tmp/selected-actions.before.json
gh api --method PUT repos/{owner}/{repo}/actions/permissions --input /tmp/actions-permissions.before.json
```

These commands change only which actions may run and the pinning rule;
other Actions settings, such as approval for first-time contributors, stay
as they are.

## Keep it private and legal

- **Example values only:** in code, tests, fixtures, docs, issues and pull
  requests, use `192.168.1.x` addresses, `aa:bb:cc:dd:ee:ff` MACs and
  names such as "Example Speaker". Never your own addresses, device or room
  names, or tokens.
- **Recordings:** record responses from real devices into a `fixtures/raw/`
  folder (git-ignored), replace every personal value, and commit only the
  scrubbed copy. The `no_personal_data` tests check this.
- **Secrets** go in `.env`, which is git-ignored. Never commit it, and never
  paste a token into an issue or a log.
- **No brand logos** in the repository: they are trademarks, supplied in
  `brand-assets/` by whoever runs Jukelight.
- **Dependencies and fonts** must allow distribution under MIT;
  `cargo deny check licenses` checks the Rust side.

By contributing, you agree that your contribution is licensed under the
project's [MIT licence](LICENSE).
