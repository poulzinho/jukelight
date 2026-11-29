# DEV-61: Review pull requests with CodeRabbit

## Why

Copilot's pull request reviews are getting too expensive. CodeRabbit
reviews public repositories for free, with its paid review features under
a separate rate limit for open-source projects, and Jukelight has been
public since DEV-56. The owner has installed the CodeRabbit GitHub App for
the repository. Without a configuration, CodeRabbit reviews with generic
rules and a noisy walkthrough; with one, it checks the project's own
rules.

## What Changes

- Add `.coderabbit.yaml` at the repository's root:
  - reviews in British English (`en-GB`) with the `chill` profile;
  - review instructions per folder, taken from the project's rules:
    example values only, no third-party logos, the dependency rule and
    vendor terms only inside adapters, the kiosk's vmin tokens and
    opacity/transform-only animation, tests first, plain language, and
    OpenSpec changes checked against their own design and tasks;
  - a quieter walkthrough: no poem, fortune, suggested reviewers or
    labels;
  - generated and vendored files left out of reviews.
- Turn off Copilot's automatic pull request reviews (a repository
  setting, by the owner).
- The pull request review process changes from requesting Copilot to
  `@coderabbitai review`.
- Bring `openspec/config.yaml` up to date, since the review instructions
  are taken from it:
  - the commit scopes in use: add `host` and `music-assistant`;
  - SQLite (settings and encrypted secrets) and the admin app are planned,
    not built;
  - the workflow names CodeRabbit as the pull request reviewer.

Non-goals:
- CodeRabbit's other features (Linear integration, issue planning, unit
  test generation, its coding agent).
- Any change to CI, the code or the specs.
- Renaming past commits that used the scope `adapter-music-assistant`.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: the change adds review tooling, not requirements. The change sets
`skip_specs: true`.

## Impact

- New `.coderabbit.yaml`, and `openspec/config.yaml` brought up to date.
- GitHub settings: Copilot's automatic reviews off (owner).
- The review step in the workflow: `@coderabbitai review` replaces the
  request to Copilot.
- Roadmap: outside the four steps; it supports all of them.
