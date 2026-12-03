## Context

GitHub's community profile looks for a code of conduct
(`CODE_OF_CONDUCT.md`) and issue templates (`.github/ISSUE_TEMPLATE/`).
Issue forms (YAML) can require fields and checkboxes, which Markdown
templates can't.

## Goals / Non-Goals

**Goals:** reports that carry what's needed to reproduce a problem;
privacy reminders where people paste details; security reports kept out
of public issues; a recognised code of conduct.

**Non-Goals:** triage automation.

## Decisions

### 1. Issue forms, not Markdown templates

Forms show labelled fields, dropdowns for the source and the orientation,
and a required checkbox: "I've replaced my own addresses, device names
and tokens with example values". Logs go in a field rendered as code.

### 2. No blank issues; security through private reporting

`config.yml` turns blank issues off, so each issue starts from a form, and
links to the repository's private vulnerability reporting, as
`SECURITY.md` asks.

Alternatives: keep blank issues (anyone can skip the privacy reminder and
the questions a bug report needs); a Markdown template beside the forms
(its text is easy to delete). Forms only fit: every report in this project
so far needed the source, the player and the logs, and the required
checkbox is the one place to stop a pasted home address or token.

### 3. Contributor Covenant 2.1, verbatim

The most widely used code of conduct, which GitHub recognises. Its
wording stays as published; it is adapted to British spelling (behaviour,
colour, sexualised, apologising), as the repository's documentation is,
and the change is noted under "Attribution", as its licence (CC BY 4.0)
asks. The contact is filled in:
`paul.gualotuna.dev+conduct@gmail.com`, an alias of the owner's commit
address, which is already public, so reports can be filtered (owner's
choice).

Alternatives: version 3.0 (newer, longer, less widely adopted so far); no
address, only the GitHub profile (GitHub has no private messages).

## Risks / Trade-offs

- [Spam to the address] → It's a filterable alias; it can be changed in
  one place.
