# DEV-59: Add issue templates and a code of conduct for contributors

## Why

GitHub rates the repository's community health at 71%: it has a README, a
licence, `CONTRIBUTING.md` and `SECURITY.md`, but no issue templates and no
code of conduct. Templates ask reporters for what a bug report needs (the
player, the source, the screen, the logs) and remind them not to post
their own addresses, device names or tokens. A code of conduct says how
people treat each other here and where to report problems.

## What Changes

- `.github/ISSUE_TEMPLATE/bug_report.yml`: an issue form asking what
  happened, what was expected, the steps, the source (BluOS player, Music
  Assistant), the player or service, the screen orientation, the Jukelight
  version and the logs; a required checkbox confirms the report uses
  example values only.
- `.github/ISSUE_TEMPLATE/feature_request.yml`: the problem, the idea,
  alternatives, and the setup.
- `.github/ISSUE_TEMPLATE/config.yml`: no blank issues; a link sends
  security reports to private vulnerability reporting.
- `CODE_OF_CONDUCT.md`: the Contributor Covenant 2.1, verbatim, with a
  conduct-only contact address (an alias of the owner's public commit
  address); linked from `CONTRIBUTING.md` and the README.

Non-goals:
- Pull request templates, discussions, labels beyond GitHub's defaults.

Roadmap step: none; repository upkeep after going open source (DEV-56).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: no behaviour changes. The change sets `skip_specs: true`.

## Impact

- New files in `.github/ISSUE_TEMPLATE/` and `CODE_OF_CONDUCT.md`; a line
  in `CONTRIBUTING.md` and `README.md`.
- New issues open through the forms.
