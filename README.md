<p align="center">
  <img src="web/kiosk/public/favicon.svg" width="112" alt="Jukelight's icon: a neon jukebox">
</p>

<h1 align="center">Jukelight</h1>

<p align="center">
  A now-playing kiosk for BluOS players and Music Assistant:<br>
  artwork, the signal path and what's up next, on a wall-mounted screen.
</p>

<!-- Badges: CI and CodeQL are live. The others are static: update the Rust
     badge with rust-toolchain.toml and the React badge with web/kiosk. -->
<p align="center">
  <a href="https://github.com/poulzinho/jukelight/actions/workflows/ci.yml"><img src="https://github.com/poulzinho/jukelight/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/poulzinho/jukelight/actions/workflows/github-code-scanning/codeql"><img src="https://github.com/poulzinho/jukelight/actions/workflows/github-code-scanning/codeql/badge.svg" alt="CodeQL"></a>
  <a href="deny.toml"><img src="https://img.shields.io/badge/dependencies-audited%20by%20cargo--deny-22d3ee" alt="Dependencies audited by cargo-deny"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-8b5cf6" alt="Licence: MIT"></a>
  <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/Rust-1.100-f472b6" alt="Rust 1.100"></a>
  <a href="web/kiosk"><img src="https://img.shields.io/badge/kiosk-React%2019-22d3ee" alt="Kiosk: React 19"></a>
  <a href="Dockerfile"><img src="https://img.shields.io/badge/runs%20in-Docker-8b5cf6" alt="Runs in Docker"></a>
</p>

Jukelight shows what your BluOS player is playing on a wall-mounted screen:
artwork, title, artists, album and progress; a diagram of the signal from
the source through the player to the speakers, with the audio quality at
each step; and what's up next, grouped by work or artist.

It follows the player itself and, if you use it, Music Assistant, including
Music Assistant's speaker groups. It turns the screen on when music starts
and off a while after it stops. It only reads; it never controls playback.

> Status: in daily use on one reference setup (see below). Settings are
> read from `.env`; an admin app is planned.

## Quickstart

You need Docker with the Compose plugin, on a machine in the same network as
your BluOS player.

```sh
git clone https://github.com/poulzinho/jukelight.git
cd jukelight
docker compose up --build -d
```

The first build compiles the backend, the kiosk and the admin app, and
takes a few minutes. Then:

1. **Open the kiosk** at `http://localhost:8080` in the browser on this
   machine, full screen. It shows "Set me up", the admin app's address and
   a setup code.
2. **Open the admin app** at that address (`http://<this machine>:8080/admin`)
   on a phone or computer. Create the admin with the setup code, then
   choose your player: Jukelight lists the players it finds on the network,
   or you type its address.

Without a kiosk on this machine, the admin can be created without the code
during the first 15 minutes after a start; after that, restart Jukelight.
Forgot the admin's password? Run `docker compose exec jukelight jukelight
reset-admin`, then create a new admin: the settings stay.

Jukelight uses host networking (see `docker-compose.yml`): it finds players
on the network over mDNS, and tells the kiosk's own browser from other
machines. Only Linux hosts are supported.

### Settings

Change these in the admin app, under Settings. They are stored in the
`jukelight-data` volume (`/data` in the container) and apply at once,
without a restart:

| Setting | Default | Meaning |
| --- | --- | --- |
| Player | | The address of your BluOS player, and its port (11000) |
| Grace period | 10 minutes | How long the screen stays on after playback stops (0 to 1440). Needs the display agent on the host, see [docs/reference-setup.md](docs/reference-setup.md) |
| Audio input limit | 90 minutes | How long an audio input (for example a CD player) keeps the screen on after its signal started (0 to 1440); the player cannot tell when the signal stops |
| Speaker names | | Your names for speakers, by the name Music Assistant shows |
| Speaker on the player's output | | The speaker plugged into the player's own output, shown under the player |
| Music Assistant | | Its address, and a token Jukelight creates by logging in once (see below) |
| Smart plug | | A Shelly (generation 2 or later): its address and password; the display agent switches it (see below) |

**Upgrading from an older version:** on the first start, Jukelight imports
`BLUOS_HOST`, `BLUOS_PORT`, `DISPLAY_GRACE_MINUTES`, `INPUT_DISPLAY_MINUTES`,
`SPEAKER_NAMES`, `PLAYER_OUTPUT_NAME`, `MA_URL` and `MA_TOKEN` from `.env`
once, so the kiosk keeps working. The token is stored encrypted. An
install that already has the admin app imports only `MA_URL` and
`MA_TOKEN`, once. After that, Jukelight ignores them all and logs each one
still set: change them in the admin app. Keep `.env` until you're happy with the
new version, so you can go back (see
[docs/reference-setup.md](docs/reference-setup.md)).

These stay in `.env` (see `.env.example`), read at every start:

| Variable | Default | Meaning |
| --- | --- | --- |
| `HTTP_PORT` | `8080` | Port for the kiosk, the admin app and the API |
| `LOG_LEVEL` | `info` | `trace`, `debug`, `info`, `warn` or `error` |
| `DATA_DIR` | `/data` | The folder with the settings database; `docker-compose.yml` keeps it in the `jukelight-data` volume |
| `JUKELIGHT_DEVICE` | | `fake:<scenario>` runs without a player (see below); the stored player stays as it is |
| `JUKELIGHT_SECRET_KEY` | | The key that encrypts stored tokens: 32 bytes in base64 (`openssl rand -base64 32`). Without it, Jukelight creates `secret.key` in the data folder (see below) |
| `BRAND_ASSETS_DIR` | `/brand-assets` | The folder with your brand logos; `docker-compose.yml` mounts `./brand-assets` there (see below) |

`.env` is git-ignored. Never commit it.

### Music Assistant

When Music Assistant plays to your player, the player only sees one long
stream. Once Music Assistant is connected, Jukelight asks it what is
playing and shows the track, the queue, the source quality and the album
colours. Without it, Music Assistant streams show as "Stream".

Connect it in the admin app: in the wizard's last step, or under Settings,
Music Assistant. Choose a server found on the network, or type its address
(for example `http://192.168.1.50:8095`). Then log in with a Music
Assistant username and password: Jukelight uses them once to create its
own long-lived token named "Jukelight", and never stores the password.
You can paste a token you created yourself instead. The admin app only
ever shows whether a token is set.

Use a dedicated Music Assistant user with the role **user**, not admin:
Jukelight only reads. Connecting again creates a new "Jukelight" token; the
old one stays listed in Music Assistant, under that user's profile, where
you can remove it.

**The secret key.** Jukelight stores the token encrypted (AES-256-GCM). The
key is kept outside the database: in `JUKELIGHT_SECRET_KEY`, or else in
`secret.key`, which Jukelight creates in the data folder on its first
start, readable only by its owner. The database alone never reveals the
token, but the volume holds both files; set `JUKELIGHT_SECRET_KEY` (for
example from a Docker secret) to keep them apart. If the key changes or is
lost, Jukelight keeps running without Music Assistant, and the admin app
asks you to connect again.

When Music Assistant plays to a group of speakers, it sends to the player
over AirPlay or Sendspin. Jukelight then asks Music Assistant whether the
AirPlay session is its own, shows the group's track and queue, and draws
every speaker of the group with the format it receives. A phone's AirPlay
stays "AirPlay". Name the speakers in the admin app's settings.

### Try it without a player

A fake player with scripted scenarios is built in:

```sh
JUKELIGHT_DEVICE=fake:playing-with-queue docker compose up --build
```

Scenarios: `playing-with-queue`, `cast-without-queue`, `long-title`,
`no-album`, `no-artwork`, `hi-res`, `album-colours`, `optical-input`,
`paused`, `stopped`, `offline`, `music-assistant`,
`music-assistant-unavailable`, `long-signal`, `upsampled`,
`unknown-quality`, `group`, `group-dropped`, `group-many`,
`group-long-names`, `airplay`, `bluetooth`, `radio`, `long-artists`,
`classical`.

### Switching the screen

Jukelight decides when the screen should be on: while music plays, and for
the grace period after it stops. A small display agent on the host
follows that decision and switches the monitor, through its power saving or
a smart plug. Without the agent, the screen simply stays on.
[docs/reference-setup.md](docs/reference-setup.md) shows how to install it.

A Shelly plug (generation 2 or later) is set up in the admin app, under
Settings, Smart plug, with its address and password; Jukelight keeps the
password encrypted. The agent, given a token from the admin app's display
agent section, gets those settings and switches the plug itself, so it can
still switch it off when Jukelight is down. Jukelight never switches the
plug. Other plugs work with commands on the host instead.

## Reference setup

Jukelight is built and tested on a mini PC with Ubuntu Server driving a 4K
monitor in kiosk mode. [docs/reference-setup.md](docs/reference-setup.md)
describes that setup: hardware, packages, the kiosk session, the display
agent and an optional smart plug, and the monitor settings. Other setups may
work but are not tested.

## Development

Requirements: Rust 1.100 (pinned in `rust-toolchain.toml`), Node.js 24.
On macOS, run the backend directly rather than in Docker: Docker Desktop
handles host networking differently, and the macOS firewall keeps an
unsigned binary from hearing the network's mDNS, so the admin app finds no
players there (typing an address works).

```sh
# Backend: format, lint, test
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Kiosk and admin app (in web/kiosk and web/admin): lint, typecheck, test
cd web/kiosk
npm ci
npm run lint && npm run typecheck && npm test

# Run against the fake player while working on the kiosk (a throwaway
# data folder: outside Docker there is no /data)
DATA_DIR=$(mktemp -d) JUKELIGHT_DEVICE=fake:playing-with-queue cargo run --bin jukelight   # API on :8080
npm run dev                                                                                # kiosk with hot reload

# The admin app the same way, in web/admin; its dev server talks to the
# same backend
(cd ../admin && npm ci && npm run dev)

# End-to-end screenshots (kiosk: landscape and portrait, 4K; admin app:
# desktop and phone, with `npm run e2e` in web/admin)
npm run build && (cd ../admin && npm ci && npm run build) && (cd ../.. && cargo build --bin jukelight)
npx playwright install chromium
npm run e2e
```

### Layout

```
crates/
  domain/            playback model, change detection, Hi-Res rule (no IO)
  application/       ports and services: session arbitration, player
                     monitor, settings, setup and the admin account
  adapter-bluos/     follows a BluOS player (long-polling), finds players
  adapter-sqlite/    keeps the settings, the admin and its sessions
  adapter-music-assistant/
                     asks Music Assistant what it plays, including groups
  adapter-fake/      scripted fake player
  adapter-artwork/   artwork proxy with opaque ids
  adapter-http/      REST and SSE API, admin API, embedded kiosk and admin app
  app/               configuration and wiring (the `jukelight` binary)
web/kiosk/           the kiosk screen (React, Tailwind)
web/admin/           the admin app (React, Tailwind)
host/display-agent/  switches the monitor on the host
openspec/            specifications and changes
```

### Brand logos

Jukelight ships no brand logos: the music services', Music Assistant's, the
player maker's and the Hi-Res Audio logo are their owners' trademarks. The
kiosk shows an icon and the name instead. To show logos, put
your own copies into `brand-assets/` next to `.env`, named by brand
(`qobuz.svg`, `spotify.svg`, `music-assistant.svg`, `bluesound.png`,
`hi-res.png`, …), in the variant for dark backgrounds. The folder is
git-ignored; Jukelight picks up added or replaced files within a few
seconds. [docs/reference-setup.md](docs/reference-setup.md) lists the
brands and where to get their official logos.

### Privacy

Test fixtures are recorded from real players but contain example values only
(`192.168.1.x`, `aa:bb:cc:dd:ee:ff`); a test enforces this. Record new
responses into a `fixtures/raw/` folder (git-ignored) and replace personal
values before committing.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) for how changes are made,
[SECURITY.md](SECURITY.md) for how to report a vulnerability, and the
[code of conduct](CODE_OF_CONDUCT.md).

## Trademarks

BluOS and Bluesound, Qobuz, Spotify, TIDAL, Deezer, Apple Music, AirPlay,
Plex, Jellyfin, Navidrome, Subsonic, Music Assistant, Bluetooth, Hi-Res
Audio and the other product names mentioned here are trademarks of their
respective owners.
Jukelight is an independent project, not affiliated with or endorsed by
any of them; it names their products only to say what it works with. For
that reason the repository contains none of their logos: whoever runs
Jukelight supplies them (see [Brand logos](#brand-logos)).

## Licence

MIT, see [LICENSE](LICENSE). The kiosk bundles the Figtree typeface, under
the SIL Open Font License 1.1.
