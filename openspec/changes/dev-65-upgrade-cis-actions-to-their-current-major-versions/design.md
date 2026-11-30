## Context

Breaking changes in the major releases, from their release notes, and what
they mean for `ci.yml`:

| Action | Majors | Breaking changes | Effect here |
|---|---|---|---|
| `actions/checkout` | v5–v7 | Node 24 (runner 2.327.1+); credentials kept in a separate file (v6); refuses to check out a fork's pull request under `pull_request_target` or `workflow_run` (v7) | None: GitHub-hosted runners, and CI runs on `pull_request` |
| `actions/setup-node` | v5–v7 | Node 24; caches npm by itself when `package.json` has a `packageManager` field (v5), npm only (v6) | None: `cache: npm` is set, and there's no `packageManager` field |
| `actions/upload-artifact` | v5–v7 | Node 24; ESM; optional unzipped uploads (v7) | None |
| `docker/setup-buildx-action` | v4 | Node 24; deprecated inputs removed | None: no inputs used |
| `docker/build-push-action` | v7 | Node 24; deprecated summary variables removed | None: `context`, `push`, `load`, `tags` stay |
| `actions-rust-lang/setup-rust-toolchain` | v2 | `build-warnings` input, default `deny`, sets `CARGO_BUILD_WARNINGS` (Cargo 1.97+); calls `Swatinem/rust-cache` v2.9.3 | Decision 2 |

## Goals / Non-Goals

**Goals:**
- Every action on its current major version, pinned as `CONTRIBUTING.md`
  says.
- CI checks exactly what it checked before.

**Non-Goals:**
- Upgrading Rust or Node; new CI checks.

## Decisions

### 1. The latest release of each current major, in one pull request

Each action moves to the newest release of its newest major version. They
go together: the changes are small, CI covers every job, and the end-to-end
screenshots show any change to the kiosk build. Alternative: one pull
request per action (seven CI runs for the same result).

### 2. Keep the warning rules as they are

CI sets `rustflags: ""` today, so the toolchain action doesn't add
`-D warnings`, and `cargo clippy … -- -D warnings` denies warnings
instead. v2 would set `CARGO_BUILD_WARNINGS=deny`, a setting Cargo only
reads from 1.97; on 1.93 its effect isn't defined by the release notes.
Setting `build-warnings: ""` keeps CI as it is. Alternative: accept the
default (a silent change of rules now, or when Rust is upgraded).

## Risks / Trade-offs

- [A major release changes behaviour the notes don't mention] → Every CI
  job runs, and the end-to-end screenshots must pass unchanged.

## Migration Plan

One pull request. Rollback: revert it; the old pins are still allowed.
