## Context

See proposal.md for why. The current state this design builds on:

- **The display agent** is one POSIX `sh` script, `host/display-agent/jukelight-display-agent`, run by the kiosk user as a systemd user unit.
  - It follows `GET /api/v1/display` (SSE, `on`/`off`) with `curl`, and switches the outputs with `swaymsg`.
  - It then runs `POWER_ON_COMMAND` or `POWER_OFF_COMMAND` from `~/.config/jukelight/display-agent.env` (mode 600). It runs them in the background, with a retry backoff (the retry interval, doubling, at most 5 minutes). It kills an older command before it starts a newer one.
  - Its fail-safe switches the power off after `FAILSAFE_SECONDS` without the backend.
  - Its tests (`crates/app/tests/display_agent.rs`) run the real script under `sh` against a local SSE server, with a fake `swaymsg`.
- **Today's plug setup** is a curl credentials file (`plug.netrc`) and two commands calling the Shelly's `Switch.Set` with `--digest`, written by hand (docs/reference-setup.md, section 7).
- **DEV-67 left:**
  - the secrets store (`SecretName`, `SecretStore`, and `SettingsWithSecret` for writing the settings and a secret in one transaction);
  - a connection service pattern (`MusicAssistantConnection`);
  - the settings document at version 2.
- **Authentication:** the admin session cookie is the only kind. Nothing authenticates an agent yet. The "from this machine" check (a loopback peer, no proxy headers, and a loopback `Host`) guards the setup code.
- **The reference plug** is a Shelly Plug M Gen3 with authentication on. It answers `GET /shelly` without a password, with `gen`, `model` and `auth_en` (tested 2026-12-26).

## Goals / Non-Goals

**Goals:**
- The backend stores and hands out the plug settings, and never switches the plug.
- The agent switches the plug without the password ever being in its argument list, a file, or the journal.
- The commands keep working exactly as today.

**Non-Goals:**
- Persisting the plug settings on the host.
- Verifying the plug password from the backend (digest authentication in Rust).
- More agents, or agents on other machines.

## Decisions

### 1. The agent switches the plug; the backend only stores and hands out

The issue says so, and the fail-safe depends on it: the agent must be able to switch the plug off when the backend is down.

- **Alternative:** the backend switches the plug, and the agent only asks it to. Rejected: a crashed backend would leave the monitor on, and the agent would need a second path to the plug anyway.

### 2. Plug settings in the settings document (version 3), the password as a secret

- **Domain:** `Settings` gains `plug: Option<Plug>`, where `Plug { kind: PlugKind::ShellyGen2, address: PlugAddress }`. The address uses the same host checks as `PlayerAddress`, without a port.
- **Storage:** `SettingsChange` gains `plug: Option<Option<(kind, host)>>`. SQLite's `DOCUMENT_VERSION` becomes 3, with a `plug` field; versions 1 and 2 still load, without a plug.
- **The password:** `SecretName::PlugPassword` (`plug/password`). It is written with the settings through `SettingsWithSecret`, in one transaction.
- **`PlugSettings`:** an application service, like `MusicAssistantConnection`. Its methods:
  - `status()` gives the kind, the address and the `TokenState` of the password.
  - `store(plug, password: Option<Secret>)` keeps the stored password when none is sent.
  - `remove()` removes both.
  - `for_agent()` gives the kind, the address and the password.
- **Names (the vendor-term exception, as for Music Assistant in DEV-67):** `PlugKind::ShellyGen2` and its stored name `shelly` name Shelly as the kind of plug the admin chooses, not its API's fields, which stay in `adapter-shelly` and the agent. A neutral kind such as "RPC plug" would hide the one thing the admin must know: which plugs work. `.coderabbit.yaml` records the exception (found in review, #73).
- **Alternatives:**
  - The whole plug (address included) as one secret. Rejected: the address isn't secret, the admin app shows it, and DEV-67 keeps addresses in the settings for the same reason.
  - No version bump, with `#[serde(default)]`. Rejected: an older Jukelight would then drop the plug silently on its next save. Refusing the document says what happened, and the setup guide's backup covers going back.

### 3. One agent token, stored as a hash in its own table

- **Storage:** migration `0004_agent_token.sql` adds `agent_token(id INTEGER PRIMARY KEY CHECK (id = 1), token_hash TEXT NOT NULL, created_at_ms INTEGER NOT NULL)`.
- **The port:** `AgentTokenRepository { replace(hash, at), hash() -> Option<(hash, at)> }`, with a contract suite run against an in-memory fake and SQLite.
- **The service:** `AgentTokens`.
  - `create()` makes 32 random bytes (`getrandom`), hex-encodes them, stores the SHA-256 hash, logs "the agent token changed", and returns the token once.
  - `check(token)` compares hashes.
  - `status()` says whether a token exists, and when it was created.
- **Alternatives:**
  - An encrypted secret holding the token. Rejected: Jukelight only needs to recognise the token, never to read it back, and a hash is enough and safer. It's the same reasoning as for the admin's sessions.
  - Several named tokens. Not needed for one agent; the table can grow later.

### 4. The agent endpoint: plain text, bearer token, this machine only

- **Route:** `GET /api/v1/agent/plug`, in `adapter-http/src/admin.rs` next to the admin routes, because it shares the "from this machine" check. The order of checks:
  1. Not from this machine: 403.
  2. No valid bearer token: 401.
  3. Otherwise: `text/plain`, `Cache-Control: no-store`.
- **The answer:** `kind shelly`, `address <host>`, and `password-base64 <base64>`; or `none`. Base64 keeps any character of the password on one line, and the host has `base64 -d` (coreutils).
- **Alternatives:**
  - JSON. Rejected: the agent is `sh`, and the host may not have `jq`. Parsing JSON in `sed` is fragile.
  - Adding the plug to the SSE display stream. Rejected: that stream is public and unauthenticated, and the kiosk reads it.
  - Dropping the loopback check and relying on the token alone. Rejected: the agent runs on the same machine in every supported setup, and the check means a leaked token is useless from the network.

### 5. Testing a plug: a new `adapter-shelly` crate

- **The probe:** `ShellyProbe` implements a `PlugProbe` port. It sends `GET http://<host>/shelly`, with an IPv6 address in brackets (the stored address has none; found in review, #73), with `reqwest` (no redirects, 5 s, as the BluOS and Music Assistant probes do). It reads `gen`, `model` and `auth_en`: `gen` of 2 or more is supported, a missing `gen` means generation 1, a non-JSON answer means not a Shelly.
- **Fixtures:** the fixtures are answers recorded from the reference plug and scrubbed.
- **Alternatives:**
  - Putting the probe in `adapter-bluos`. Rejected: vendor terms stop at their own adapter.
  - Also checking the password with an authenticated `Switch.GetStatus`. That would need digest authentication in Rust, and it's a non-goal; the agent's log shows a refused password.

### 6. The agent: ask before each switch, keep the last answer in shell variables

- **When to ask:** in `power()`, before it starts the background switch, the agent asks `GET $JUKELIGHT_URL/api/v1/agent/plug` with `curl --max-time 3`. The token is sent from standard input with `curl --config -` (`header = "Authorization: Bearer …"`), so it isn't in the argument list.
  - On success, it parses the lines into `plug_kind`, `plug_address` and `plug_password`, in the main shell.
  - On failure, the variables keep their last values.
  - On 401, it logs once.
- **Why then:** a shell's background job can't hand values back to the main shell. Asking in the main shell right before each switch needs no file and no extra process, and always uses current settings. The fail-safe goes through `power()` too, so it uses the last settings when the request fails.
- **Switching:** the background retry loop gets a switch function instead of a command string.
  - With commands configured, the function runs them (`sh -c`), as today.
  - Otherwise, with a Shelly plug, it runs `curl -fsS --max-time 5 --digest --config - -o /dev/null "http://$host/rpc/Switch.Set?id=0&on=$on"`, where `$host` is the address, or an IPv6 address in brackets (found in review, #73). The `user = "admin:…"` line comes from standard input, with `\` and `"` escaped for curl's config format.
  - The backoff, the first-failure log and the "kill the older switch" rule stay as they are.
- **The plug's port:** the stored address has no port, as Shelly plugs answer on 80. The agent reads `PLUG_PORT` (default 80), which also serves a plug behind port forwarding, and lets the tests use a fake plug on a free port.
- **Precedence:** commands win. The agent logs "POWER_ON_COMMAND/POWER_OFF_COMMAND are set: ignoring the plug settings from Jukelight" once.
- **Alternatives:**
  - A `plug.netrc` written by the agent in `$XDG_RUNTIME_DIR`. Rejected: a file, even on tmpfs, is what the issue wants gone, and curl's config on standard input avoids it.
  - Refreshing on a timer. Rejected: the shell can't update the main loop's variables from a timer job.
  - The plug settings winning over the commands. Rejected: commands set on the host are the more deliberate choice, and existing setups must keep working unchanged.

### 7. Admin routes and app sections

- **Plug routes:**
  - `GET /api/v1/admin/plug` answers `{kind, address, password: "set"|"not-set"|"unreadable"}` or `{kind: null, …}`.
  - `PUT /api/v1/admin/plug` takes `{kind, address, password?}`. A missing or empty password keeps the stored one.
  - `DELETE /api/v1/admin/plug` removes the plug.
  - `POST /api/v1/admin/plug/test` takes `{address}` and answers `{generation, model, authentication}`, or 422 with `no-answer`, `not-a-shelly` or `shelly-gen-1`.
- **Agent token routes:**
  - `GET /api/v1/admin/agent-token` answers `{exists, createdAt}`.
  - `POST /api/v1/admin/agent-token` answers `{token, createdAt}`, the only answer ever to hold it.
- **The settings page** gets a "Smart plug" section (type shown as "Shelly Gen 2 or later", address, password, Test, Save, Remove) and a "Display agent" section (the token's state, then "Create a token" or "Create a new token"). The token is shown once, in a read-only field, with the line to add to `display-agent.env`.

### Tests per layer

- **Domain unit:** `PlugAddress` (the host rules, no port) and `Settings::change` with a plug.
- **Application with fake ports:**
  - `PlugSettings`: store with and without a password, keeping the stored password, remove, unreadable.
  - `AgentTokens`: create, replace, check, and the log line without the token.
- **Port contract suites:** `agent_token_repository_contract` against the in-memory fake and SQLite. The settings contract covers a plug.
- **Adapter fixtures:**
  - SQLite: document version 3, versions 1 and 2 loading, migration 0004, only the hash stored.
  - Shelly: recorded `/shelly` answers (Gen 3 with authentication, Gen 1, a non-Shelly page), no answer, no redirect followed.
- **HTTP:** every plug and agent token route with and without a session, JSON only, and no password in any admin answer. The agent endpoint: this machine with the right token, without it, with an old token, from another machine, behind a proxy, and the plain-text format.
- **Display agent:** the real script against a local backend serving `/api/v1/display` and `/api/v1/agent/plug`, and a local fake Shelly that checks digest authentication.
  - The plug is switched on and off, a refused password backs off, the last settings are kept when the backend is gone (the fail-safe too), and a removed plug is not switched.
  - Commands win, with one log line.
  - No token means no request.
  - A `curl` wrapper on `PATH` records every argument list, to check the password and the token never appear in one.
- **Admin app:** Vitest and Testing Library for both sections (test results, the password kept, the token shown once, the pseudo-locale), and Playwright against the real backend with a local fake Shelly.

## Risks / Trade-offs

- **[Risk] The plug password leaves Jukelight, in plain text over loopback HTTP, to whoever holds the agent token on that machine.** → The endpoint answers only on the machine itself, and only with the token. The token is stored hashed in Jukelight, and in a mode-600 file of the kiosk user on the host. The spec names this as the one exception to "secrets never leave".
- **[Risk] Other processes on the host with host networking can reach the endpoint.** → They still need the token, which only the kiosk user's file holds.
- **[Risk] After a host restart while Jukelight is down, the agent has no plug settings**, so the fail-safe switches only the outputs. → Accepted (non-goal). The monitor's own standby covers it on most setups, and the agent asks again at its next switch.
- **[Risk] A Shelly with authentication on refuses every switch when the stored password is wrong, and locks itself after too many attempts.** → The backoff stays (1, 2, 4 … up to 300 seconds), and the admin app's test shows whether authentication is on. The guide explains the agent's log line.
- **[Trade-off] Settings version 3 means an older Jukelight refuses the volume.** → The setup guide's backup step (added by DEV-67's review) covers going back.

## Migration Plan

1. Deploy as usual. Migration 0004 runs, and the settings document is saved as version 3 on its first change.
2. In the admin app:
   - Set the plug (Test, then Save with the password).
   - Create an agent token, and add `JUKELIGHT_AGENT_TOKEN=…` to `~/.config/jukelight/display-agent.env` on the host.
3. Install the new agent script, then remove `POWER_ON_COMMAND`, `POWER_OFF_COMMAND` and `plug.netrc`. Restart the agent.
4. **Rollback:**
   - Put the commands back to switch from the host again; the new agent honours them.
   - For the backend, restore the volume backup from before the upgrade (see the setup guide).
