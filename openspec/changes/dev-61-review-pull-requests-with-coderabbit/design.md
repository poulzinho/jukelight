## Context

CodeRabbit reads `.coderabbit.yaml` from the pull request's branch and
validates it against its published schema (`schema.v2.json`). The keys
used here were checked against that schema: `language` (with `en-GB`),
`tone_instructions` (at most 250 characters), `reviews.profile`
(`quiet`, `chill`, `assertive`), `reviews.path_instructions` (a glob and
instructions per entry), `reviews.path_filters`, the walkthrough switches
(`poem`, `in_progress_fortune`, `suggested_reviewers`, `suggested_labels`)
and `reviews.auto_review`.

Public repositories with fewer than 10 stars get reviews only when someone
asks for one (`@coderabbitai review`); above that, automatic reviews follow
`reviews.auto_review`.

## Goals / Non-Goals

**Goals:**
- Reviews that check Jukelight's own rules, in the project's language.
- Little noise: findings, not decoration.

**Non-Goals:**
- Replacing CI's checks (fmt, clippy, tests, `cargo deny`, CodeQL).
- CodeRabbit's planning, test generation and agent features.

## Decisions

### 1. The `chill` profile, in British English

`chill` posts critical, major and minor findings, up to 20 inline. It is
the closest to Copilot's reviews, which the workflow is used to.
Alternatives: `assertive` adds trivial findings, which CI's linters
already cover; `quiet` posts only the most important, which would miss the
project's rules on wording and example values. Reviews are in `en-GB` to
match the project's writing.

### 2. The project's rules as path instructions

One instruction for all files carries the cross-cutting rules: example
values only, no third-party logos, plain language. Further entries per
folder carry the local rules: `crates/domain/**` (no IO), `crates/adapter-*/**`
(vendor terms stop here; fixtures scrubbed), `web/kiosk/**` (vmin tokens,
opacity and transform only, no font or asset from the internet),
`openspec/**` (scenarios as WHEN/THEN; tasks test-first; check code
against the change's design and tasks), and the README and docs (plain
language, example values). Alternative: CodeRabbit's
`knowledge_base.code_guidelines`, which reads guideline files. Set aside:
the rules live in `openspec/config.yaml` and `CONTRIBUTING.md` in prose
meant for people; short, review-shaped instructions are more reliable.

### 3. A quieter walkthrough

The summary and the walkthrough stay; the poem, the fortune message,
suggested reviewers (there is one maintainer) and suggested labels (the
repository uses none) are turned off.

### 4. Automatic reviews stay on

`reviews.auto_review.enabled` stays `true`, without draft pull requests.
Below 10 stars CodeRabbit reviews only on request anyway; above, reviews
start by themselves, as Copilot's did. Alternative: off, always on request.
Set aside: the review step would depend on remembering to ask.

### 5. Generated files are not reviewed

`path_filters` leaves out `Cargo.lock`, `web/kiosk/package-lock.json`,
`web/kiosk/dist/**` and scrubbed test fixtures' bulk JSON and XML. Lock
files change with every dependency update and are checked by
`cargo deny` and CI instead.

### 6. The project's rules brought up to date with the repository

The review instructions come from `openspec/config.yaml`, so its stale
lines would become wrong review findings. Checked against the repository
and its history:
- Scopes: `host` (the display agent, 4 commits) and the Music Assistant
  adapter (4 commits, as `adapter-music-assistant`) are in use but not
  listed. They are added as `host` and `music-assistant`, in the short
  style of `bluos`. Past commits keep their subjects.
- SQLite via sqlx and the admin app are not built yet: no crate depends on
  sqlx, and there is no `web/admin`. The context marks both as planned
  (DEV-6) instead of describing them as present.
- The workflow names the reviewer: CodeRabbit, asked with
  `@coderabbitai review`; its findings become tasks like any review.
Alternative: a separate change for the config. Set aside: CodeRabbit would
review against stale rules until it lands.

## Tests

- No behaviour changes, so no unit, adapter or contract tests.
- `.coderabbit.yaml` validated against CodeRabbit's JSON schema before
  committing.
- The pull request that adds the file gets a CodeRabbit review that
  follows it: British English, no poem, and no comments on lock files.

## Risks / Trade-offs

- [OSS rate limits run out on a busy day] -> ask again later; CI still
  gates the merge.
- [CodeRabbit's terms or limits change] -> the configuration is one file;
  removing it and the app restores the previous state.
- [The first reviews are noisy] -> tune the profile and instructions in a
  follow-up after a few pull requests.
