## 1. The social preview (one pull request, DEV-58)

- [x] 1.1 `.github/social-preview/`: `card.html`, the CC0 cover, `render.mjs` and a README with the source, the licences and how to render and upload (decisions 1 to 3)
- [x] 1.2 Render the PNG with `render.mjs` from a clean checkout and check it against the draft the owner approved (done: rendered after `npm run build` and `cargo build`; same layout and data as the approved draft. Fixed on the way: wait until the fake player is online and playing, report the stand-in event stream as open, and serve a small blurred backdrop as the backend does)
- [ ] 1.3 Open the pull request; every CI job passes
- [ ] 1.4 Verify: CodeRabbit's review handled
- [ ] 1.5 The owner uploads the PNG under Settings → General → Social preview, from this branch, before the merge
