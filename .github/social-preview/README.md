# Social preview

`social-preview.png` (1280 × 640 px) is the image GitHub shows when someone
shares a link to the repository. It shows the real kiosk playing the *Open
Goldberg Variations*.

## Render it again

When the kiosk changes, render the card again from the repository's root:

```sh
(cd web/kiosk && npm ci && npx playwright install chromium && npm run build)
cargo build
node .github/social-preview/render.mjs
```

The script starts the backend with the fake `classical` scenario, gives the
kiosk the album's track, queue and cover, takes a screenshot, and places it
in `card.html`. Then upload the PNG under **Settings → General → Social
preview** (GitHub has no API for it).

## Sources and licences

- *Open Goldberg Variations*: J. S. Bach, Goldberg Variations, BWV 988,
  played by Kimiko Ishizaka (2012). The recording, the score and the cover
  are dedicated to the public domain under
  [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Cover:
  [Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Cover_of_the_Open_Goldberg_Variations.jpg)
  (`open-goldberg-variations.jpg`). Track titles:
  [MusicBrainz](https://musicbrainz.org/release/3c53507c-8a62-4c00-933f-d5bfda475b02).
- Font: Figtree (SIL Open Font License 1.1), from the kiosk's dependencies.
- The icon is Jukelight's own (`web/kiosk/public/favicon.svg`).
- The player and the speakers are the fake scenario's example names. No
  third-party logos: service names appear as plain text only.
