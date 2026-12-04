## 1. The social preview (one pull request, DEV-58)

- [x] 1.1 `.github/social-preview/`: `card.html`, the CC0 cover, `render.mjs` and a README with the source, the licences and how to render and upload (decisions 1 to 3)
- [x] 1.2 Render the PNG with `render.mjs` from a clean checkout and check it against the draft the owner approved (done: rendered after `npm run build` and `cargo build`; same layout and data as the approved draft. Fixed on the way: wait until the fake player is online and playing, report the stand-in event stream as open, and serve a small blurred backdrop as the backend does)
- [x] 1.6 CodeRabbit: the README installs Playwright's Chromium before rendering
- [x] 1.7 CodeRabbit: `render.mjs` starts the browser inside the clean-up, stops the backend and removes its folder even when closing the browser fails, refuses a port that is already in use, and stops if its backend exits (done: checked with a listener already on the port: it stops with "port 18990 is in use" and leaves no backend; a normal run still renders)
- [x] 1.3 Open the pull request; every CI job passes (done: all checks pass)
- [x] 1.4 Verify: CodeRabbit's review handled (done: two findings and two summary notes fixed; merge risk minimal; approved by the owner)
- [x] 1.8 Owner's review: keep everything outside GitHub's recommended 40 pt (80 px) border; the margins were 72 px (decision 3) (done: 88 px margins and a narrower screenshot; checked with the 80 px border drawn over the card)
- [x] 1.5 The owner uploads the PNG under Settings → General → Social preview, from this branch, before the merge (done 2026-12-04: the API reports a custom image, identical pixel for pixel to the committed PNG)
