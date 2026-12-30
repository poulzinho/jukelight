# DEV-6: Set Jukelight up and change its settings in a browser

A stack of four layers, one Linear sub-issue of DEV-6 each (DEV-71 to
DEV-74): stored settings and live changes, admin accounts and the admin
API, the admin app, and the kiosk's "Set me up" screen with the docs.
Part of roadmap step 4 (finished kiosk and admin).

## Why

Setting Jukelight up today means editing `.env`, knowing the player's IP
address, and restarting the container for every change. The reference
setup guide has about 60 manual commands. People who can run
`docker compose up` should be able to set Jukelight up and change its
settings in a browser, without editing a file or knowing an address.

Network tests on the reference setup (2026-12-26) showed what is
possible:

- The player announces itself over mDNS, so the admin app can list it.
- The container must use host networking to see those announcements, and
  to tell the kiosk's own browser (on the same machine) from other
  machines on the network.

## What Changes

- **Stored settings:** the player's address, the grace period, the audio
  input limit and your speaker names are kept in a SQLite database under
  `/data` (a new Docker volume). They survive restarts and apply without a
  restart: changing the player switches the kiosk to the new player
  without dropping its live stream.
- **`.env` becomes a first-start seed:** on the first start of this
  version, the settings in `.env` are imported once, so current installs
  keep working. After that the admin app is the source of truth; a
  setting still in `.env` only logs that it is ignored.
  **BREAKING** for anyone who changes those settings in `.env` after the
  upgrade: the change no longer applies.
- **`BLUOS_HOST` is no longer required.** Without a player, Jukelight
  starts and waits to be set up.
- **Admin account:** one admin with a username and password (Argon2).
  Creating it needs a one-time setup code, which only the kiosk's own
  browser can see. If no kiosk runs on the same machine, the account can
  be created without the code, but only in the first 15 minutes after a
  start. A command inside the container removes the admin, so setup opens
  again.
- **Admin API** under `/api/v1/admin/*`, behind the admin's login: read
  and change the settings, find players on the network, test a player's
  address.
- **Admin app** at `/admin`, a separate React app (`web/admin`) built into
  the binary like the kiosk. The first wizard creates the admin, then
  chooses the player: players found on the network are listed, typing an
  address is the fallback, and "Test" checks it before saving. A settings
  page changes the same settings later. English, with the text kept in
  one file so it can be translated.
- **"Set me up" screen on the kiosk:** while no player is set, the kiosk
  shows the admin app's address and, in its own browser only, the setup
  code. The screen stays on until a player is set.
- **Host networking** by default in `docker-compose.yml`.
- **Docs:** the new install steps, what `/data` holds, removing the admin.

### Non-goals

- Music Assistant: it keeps reading `MA_URL` and `MA_TOKEN` from the
  environment until DEV-67 connects it by login and stores its token
  encrypted. No secret is stored by this change.
- The kiosk options DEV-6's issue listed (Hi-Res rule, clock format,
  animations, show queue, show quality): those behaviours don't exist
  yet. DEV-7 builds them and adds them to the settings page this change
  creates.
- The status page (DEV-68), the display agent's plug settings (DEV-69),
  the host install script (DEV-70), published images, logo uploads
  (DEV-7).
- More than one admin, roles, or login from outside the home network.

## Capabilities

### New Capabilities

- `configuration`: the stored settings, their defaults and limits, the
  first-start import from the environment, the settings that stay in the
  environment, and applying changes live.
- `administration`: the setup state, the setup code and window, the admin
  account, login and sessions, removing the admin, the admin API, the
  admin app's wizard and settings page.

### Modified Capabilities

- `playback-monitoring`: switching to another player while running, and
  running without a player.
- `display-control`: a new grace period or input limit applies at once;
  the display stays on until a player is set.
- `device-bluos`: finding players on the network, and testing an address.
- `published-api`: the setup state for the kiosk, and the admin app's
  files.
- `kiosk-display`: the "Set me up" screen.

## Impact

- `crates/domain`: `Settings` and their limits.
- `crates/application`: `SettingsRepository`, `AdminRepository`,
  `PlayerDiscovery` and `PlayerProbe` ports; the monitor follows a
  changing device; the display controller follows a changing policy;
  speaker names follow the settings; the setup and admin services.
- New crate `crates/adapter-sqlite` (`rusqlite`, bundled SQLite).
- `crates/adapter-bluos`: discovery over mDNS (`mdns-sd`), the address
  test.
- `crates/adapter-http`: `/api/v1/setup`, `/api/v1/admin/*`, session
  cookies, the admin app at `/admin`.
- `crates/app`: `DATA_DIR`, the first-start import, the supervisor that
  rebuilds the device monitor, the `reset-admin` command.
- New `web/admin` (React, TypeScript, Vite, Tailwind); `web/kiosk` gains
  the "Set me up" screen.
- `Dockerfile` (admin build stage, `/data`), `docker-compose.yml` (host
  networking, data volume), `.env.example`, `README.md`,
  `docs/reference-setup.md`.
- CI: the web job also checks the admin app, so it is renamed, together
  with its check in `.github/rulesets/main.json`; the e2e job also takes
  the admin app's screenshots.
- New dependencies, all MIT or Apache-2.0 (checked by `cargo deny`):
  `rusqlite`, `argon2`, `mdns-sd`, `if-addrs`, `rand`, `sha2`.
