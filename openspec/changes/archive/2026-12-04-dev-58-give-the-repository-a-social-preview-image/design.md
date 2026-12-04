## Context

GitHub shows a repository's social preview at 1280 × 640 px (2:1) and
recommends keeping the content inside a safe margin, because some sites
crop the card. The image lives in the repository's settings; GitHub has no
REST or GraphQL endpoint to set it.

## Goals / Non-Goals

**Goals:** a card that shows the real kiosk; a source anyone can render
again; no personal data and no third-party logos.

**Non-Goals:** automating the upload; a light variant.

## Decisions

### 1. Show the real kiosk with a real, public-domain album

The card shows a screenshot of the kiosk, not a drawing. The album is the
*Open Goldberg Variations* (Kimiko Ishizaka, 2012): the recording, the
score and the cover are dedicated to the public domain (CC0; the cover's
licence is on Wikimedia Commons), so the card needs no credit or licence of
its own. The track titles come from MusicBrainz.

Alternatives: the e2e example data (plain gradient art, less telling);
covers under CC BY-SA 4.0 with a permission ticket on Commons ("Troubled
Waters", "Capturas del único camino") have no verifiable track list, and
would make the card share-alike with a required credit. Covers with other
licences or unclear sources were ruled out.

### 2. Render from the real backend, with the album swapped in

`render.mjs` starts the backend with the fake `classical` scenario (the
same one the e2e tests use) and opens the kiosk with Playwright, which
answers the player request with the album's data and the art requests with
the cover. The event stream is replaced by one that stays open, so the
kiosk shows no "Reconnecting" badge. The signal path, the player and the
speakers stay as the fake scenario has them ("Example Player",
"Example Speaker", FLAC 16/44.1, "Qobuz" as text). The script then renders
`card.html`, which places the screenshot next to the icon and the text.

Alternative: a new fake scenario in the backend. More code for an image.

### 3. Layout

Dark background with one soft glow; the icon (dark palette, inlined from
`web/kiosk/public/favicon.svg` by the script) as a 72 px logo beside the
name; the line "A now-playing screen for BluOS players and Music
Assistant", a second line, and labels "Open source", "MIT",
"Self-hosted"; the kiosk screenshot in a frame on the right. Everything
stays at least 88 px from the edges, outside GitHub's recommended 40 pt
(80 px) border. Font: Figtree, as in the kiosk.

## Risks / Trade-offs

- [The card gets out of date when the kiosk changes] → Render again with
  `render.mjs` and upload; the README says how.
- [The upload is manual] → It's done once per change of the card.
