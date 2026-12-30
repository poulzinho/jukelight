# DEV-75: Update the kiosk's Vite past the dev server advisory

## Why

Dependabot reports a critical advisory for Vite 8.3.0 up to 8.3.6: a
development server that listens on the network lets others run code on
the machine. The kiosk on `main` uses Vite 8.3.5.

The kiosk that Jukelight serves is a build; it never runs Vite's
development server, so installations aren't exposed. Anyone working on
the kiosk with `npm run dev` is.

## What Changes

- The kiosk's Vite moves to 8.4.6, the current 8.x release and the version
  the admin app in the DEV-6 stack already uses. `package.json` asks for
  at least that version, so a fresh install can't pick an affected one.
- Nothing else changes: same build output, same tests.

Not in scope: other dependency updates.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None: the kiosk's behaviour doesn't change, so there are no spec deltas.

## Impact

- `web/kiosk/package.json` and `web/kiosk/package-lock.json`.
- The DEV-6 stack's kiosk lock file will meet this change when the stack
  is rebased onto `main` after this merges.
- Roadmap: maintenance, outside the four roadmap steps.
