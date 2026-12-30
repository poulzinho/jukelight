## Context

- `crates/app/src/config.rs` reads every setting from the environment
  once; `crates/app/src/lib.rs` wires a fixed device, fixed providers, a
  fixed `DisplayPolicy` and fixed `SpeakerNames`, and binds `0.0.0.0`.
- `PlayerMonitor::run(device)` follows one `DeviceMonitor` until its
  stream ends. The HTTP layer holds only a `PlayerHandle` (watch and
  broadcast receivers), so the monitor's channels can outlive a change of
  device.
- `DisplayController::new(policy, clock)` takes its policy once.
- The kiosk is a Vite build that `crates/adapter-http/build.rs` copies
  into `$OUT_DIR/kiosk` and `rust-embed` serves at `/`.
- `docker-compose.yml` uses bridge networking and has no data volume; the
  image has no `/data` folder.
- Network tests (2026-12-26, see DEV-6's agent notes): the player
  announces `_musc._tcp` over mDNS; `/SyncStatus` gives its name.

## Goals / Non-Goals

**Goals:**
- Settings change live, through one path: store, then publish on a watch
  channel that every consumer follows.
- The kiosk's live stream and the display agent's connection never drop
  because a setting changed.
- An admin account nobody else on the network can claim first, without a
  terminal on the common setup (kiosk and container on one machine).

**Non-Goals:**
- Secrets at rest (DEV-67), HTTPS (a reverse proxy can add it), several
  admins, translations beyond English.

## Decisions

### 1. SQLite through `rusqlite`, in a new adapter crate

`crates/adapter-sqlite` implements the `SettingsRepository` and
`AdminRepository` ports with `rusqlite` (bundled SQLite), in
`$DATA_DIR/jukelight.db`, WAL mode. Migrations are numbered SQL scripts,
applied in order, with SQLite's `user_version` as the schema version.
Tables: `settings` (one row: a JSON document and its schema version),
`admin` (at most one row: username, Argon2 hash, created), `sessions`
(SHA-256 of the session id, expiry). Calls run in `spawn_blocking`; the
load is a handful of queries per admin action.

- *Alternative:* `sqlx`, which DEV-6 first named. Rejected: compile-time
  checked queries need a database or a cached query file at build time,
  for a few small tables.
- *Alternative:* a JSON file. Rejected: sessions and DEV-67's secrets
  want transactions; atomic file writes would grow into a database.
- *Alternative:* one row per setting. Rejected: a change is all or
  nothing, and one document versioned as a whole is simpler to migrate.

### 2. Settings in the domain, the service in the application

`domain::Settings` (player, grace period, input limit, speaker names,
output speaker name) validates itself: `Settings::change(&self, change)`
returns the new settings or the list of refused fields with reasons, the
same messages for the API and the import. `application::SettingsService`
loads them, stores a change through the repository, then publishes the
new `Settings` on a `watch` channel. Consumers derive what they need from
that one channel.

- *Alternative:* validation in the HTTP layer. Rejected: the import from
  the environment needs the same rules.

### 3. Live changes: the monitor follows a device slot

`PlayerMonitor::run` takes a `watch::Receiver<DeviceSlot>` instead of one
device, where `DeviceSlot` is `None` or a device with a generation
number. On a change it drops the old device's stream (which ends its
connection), clears `last_device`, publishes an offline snapshot with no
name, and follows the new stream. The same applies to speaker names
(`watch::Receiver<SpeakerNames>`, applied on the next rebuild, and a
rebuild at once). `DisplayController::run` takes a
`watch::Receiver<DisplayPolicy>`; the policy gains a "waiting for setup"
mode, always on. On a new policy it re-decides with the same
`inactive_since`, which gives "counting from when the player became
inactive". A supervisor in `crates/app` follows the settings channel,
builds a `BluosMonitor` when the player's address changes, and feeds the
slot, the names and the policy.

- *Alternative:* restart the process on every change. Rejected: the
  kiosk's stream and the display agent's connection drop, and Docker's
  restart policy becomes part of the feature.
- *Alternative:* rebuild the monitor and the router. Rejected: the
  HTTP layer would need to swap handles under live streams.

### 4. Admin login: username, Argon2, sessions in the database

The password is hashed with Argon2id (the `argon2` crate's defaults).
A login creates a random 32-byte session id, sent as the cookie
`jukelight_session` (`HttpOnly`, `SameSite=Strict`, `Path=/`, 30 days);
the database keeps only its SHA-256, so a copy of the database can't be
used to log in. Each admin gets a random id, stored with each of its
sessions: a session is stored only while that admin exists (in one
statement) and accepted only for it, so a login that overlaps
`reset-admin` can't hand a session to the next admin; the first session
is stored in the same transaction as the admin. Requests that change something must send
`Content-Type: application/json`: with `SameSite=Strict`, this stops
other sites from sending changes, since a cross-site JSON request needs
a CORS preflight that Jukelight never allows. Failed logins are counted
per address in memory (5 in a row, then 1 minute). Attempts still being
checked count towards the limit, so attempts sent at once can't all pass
the check; a success clears only the finished failures.

- *Alternative:* `ADMIN_TOKEN` in the environment, the earlier plan.
  Rejected: it means editing a file, against this change's goal.
- *Alternative:* no login on the home network. Rejected: anyone on the
  network, a guest's phone included, could change the player.
- *Alternative:* HTTP Basic auth. Rejected: browser dialogs, no logout.

### 5. Setup code for the kiosk's own browser, window as fallback

From the exploration's three options (code only on the same machine, a
time window like Portainer's, the code in the log like Jupyter's): the
code is given only to loopback requests without forwarding headers, read
from the connection's peer address (`ConnectInfo`), and addressed to
`localhost`, `127.0.0.1` or `[::1]`: a page that rebinds its own name to
127.0.0.1 in the kiosk's browser sends its own name in `Host`. This works because
the container uses host networking and the kiosk's Chromium runs on the
same machine. When no kiosk runs there, no loopback request ever receives
the code, so a 15-minute window after the start lets the admin be created
without it; once a loopback request has received the code, the window
closes, so an attacker on the network can't race the owner who sees the
code. Creating the admin holds the setup state from the code check until
the admin is stored, so a request for the code waits for a creation on
its way. The log never shows the code: a log is often shared in bug reports.

The server reads whether an admin exists from the database on each setup
or admin request, so `jukelight reset-admin` (a subcommand of the same
binary, run with `docker compose exec`) takes effect without a restart:
when the server sees the admin gone, it creates a new code and opens a new
window from that moment. An admin that exists at start is noted then, so
the server notices its removal even before any setup request.

### 6. Finding and testing players in the BluOS adapter

`PlayerDiscovery` and `PlayerProbe` are application ports, implemented in
`crates/adapter-bluos`: discovery browses `_musc._tcp.local.` with
`mdns-sd` for 5 seconds and keeps one IPv4 address per announced
instance; the probe asks `/SyncStatus` with a 5-second timeout through the
adapter's parser, accepts only a `SyncStatus` answer from that URL, and
follows no redirects (nor does the monitor of a saved player). The vendor's service name and
attributes stay in the adapter.

- *Alternative:* LSDP (BluOS's own UDP discovery on port 11430).
  Rejected: the reference player announces itself over mDNS, which needs
  no protocol code of ours.

### 7. Host networking by default

`docker-compose.yml` uses `network_mode: host` and drops `ports`. mDNS
multicast doesn't cross Docker's bridge, and through the bridge the
kiosk's requests arrive from the bridge's gateway, not from loopback.
Music Assistant's Docker install requires host networking too.

- *Alternative:* bridge networking with an mDNS reflector. Rejected:
  more moving parts, and still no loopback.

### 8. A separate admin app, embedded like the kiosk

`web/admin` is its own Vite app (React, TypeScript strict, Tailwind v4)
built with `base: "/admin/"`. `build.rs` copies its `dist` into
`$OUT_DIR/admin` (or a placeholder page) and the router serves it at
`/admin`, with the page as the fallback for any other `/admin/...` path.
Its theme uses Jukelight's colours with `rem` sizes: it is read at arm's
length, not across the room, so the kiosk's `vmin` tokens don't fit. It
has three views (create the admin, choose the player, settings), chosen
from the setup state and the path, with no router library. Its text lives
in `src/messages/en.ts`, read through a `t()` helper; a test renders
every view with a pseudo-locale and fails on any text not from the
messages.

- *Alternative:* the admin inside the kiosk app. Rejected: the kiosk
  runs all day at 4K, and its bundle should stay lean.

### 9. The kiosk asks for the setup state, slowly once ready

The kiosk reads `GET /api/v1/setup` every 5 seconds while the state isn't
"ready", and every 60 seconds once it is (so `reset-admin` shows within
a minute). The setup state stays out of the snapshot and its live stream.

- *Alternative:* an event in the live stream. Rejected: it changes the
  snapshot's API for a state that matters once.

### 10. The admin app's addresses

The backend builds the addresses from the machine's host name
(`<name>.local`, which the host's Avahi announces) and its private IPv4
addresses (`if-addrs`, already used by `mdns-sd`), with `HTTP_PORT`.

### Tests per layer

- Domain unit: `Settings` limits and messages; `DisplayPolicy`'s setup
  mode.
- Application with fake ports: the settings service (store, publish,
  refuse); the monitor switching devices and running without one; the
  display controller with a changing policy; the setup service (code,
  window, loopback, reset), with a fake clock.
- Adapter: `adapter-sqlite` against a temporary folder (migrations,
  settings, admin, sessions); BluOS discovery with a parsed announcement,
  the probe against recorded `/SyncStatus` fixtures (scrubbed).
- Port contract suites: one suite each for `SettingsRepository` and
  `AdminRepository`, run against the SQLite adapter and the in-memory
  fake.
- HTTP: setup, login, sessions, the 401s, the JSON rule, loopback and
  forwarded requests, `/admin` and its fallback.
- App: the first-start import, ignored variables, `reset-admin`.
- Admin app components (Vitest, Testing Library): each wizard step,
  refused values, the pseudo-locale test; Playwright screenshots of each
  view.
- Kiosk components: the "Set me up" screen and the idle line;
  screenshots in landscape and portrait.

## Risks / Trade-offs

- [The password crosses the home network in plain HTTP] → The same as
  Music Assistant's and most home servers' defaults; the docs show how to
  put a reverse proxy with HTTPS in front. A proxy sends forwarding
  headers, so it never receives the code.
- [Any program on the kiosk's machine can read the setup code] → Whoever
  runs programs there owns the machine anyway; the code only matters
  until the admin exists.
- [Host networking takes port 8080 on the host directly] → `HTTP_PORT`
  still changes it; the docs say so.
- [Docker Desktop (macOS, Windows) handles host networking differently]
  → Only Linux hosts are supported, as before; development on a Mac runs
  the binary directly.
- [A setting edited in `.env` after the upgrade silently stops working]
  → The log names each ignored variable at every start, and the release
  notes and docs say so.
- [mDNS doesn't cross VLANs or some mesh Wi-Fi] → Typing an address stays
  in the wizard.
- [Jukelight's mDNS search shares port 5353 with the host's Avahi; and on
  macOS the firewall keeps an unsigned binary from hearing the network,
  so discovery can't be checked on a Mac (found while applying 2.5)] →
  To be checked on the reference host (task 2.6); typing an address
  always works.

## Migration Plan

1. Pull and rebuild as usual. The new compose file adds the data volume
   and host networking.
2. On the first start, the player and timings from `.env` are imported;
   the kiosk keeps working. Its idle screen shows "Finish setup at" with
   the admin app's address and the code.
3. Create the admin in the admin app.
4. Rollback: the previous image ignores `/data` and reads `.env` again,
   so keep `.env` until the new version is accepted.
