# DEV-58: Give the repository a social preview image

## Why

When someone shares a link to the repository, GitHub shows a generated card
with the owner's avatar and the repository's name. A social preview image
that shows Jukelight itself makes the link recognisable and says what the
project does.

## What Changes

- A 1280 × 640 px card: the icon and the name, one line on what Jukelight
  is ("A now-playing screen for BluOS players and Music Assistant"), and a
  screenshot of the real kiosk playing the *Open Goldberg Variations*
  (Kimiko Ishizaka; music, recording and cover dedicated to the public
  domain, CC0), with its track list from MusicBrainz.
- Its source in `.github/social-preview/`: the card's HTML, the CC0 cover,
  a script that renders the kiosk screenshot and the card, and the PNG.
  So the card can be rendered again when the kiosk changes.
- The owner uploads the PNG under **Settings → General → Social preview**:
  GitHub has no API for it.

Non-goals:
- No change to the kiosk, the backend or the e2e screenshots.
- No third-party logos: service names appear as plain text only.

Roadmap step: none; repository presentation after going open source
(DEV-56).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: no behaviour changes. The change sets `skip_specs: true`.

## Impact

- New folder `.github/social-preview/` (about 1.5 MB with the cover and
  the PNG).
- The repository's social preview setting, uploaded by the owner.
