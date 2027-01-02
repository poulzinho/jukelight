## Context

See proposal.md for why. The current state this design builds on:

- **Music Assistant is configured at start only.**
  - `crates/app/src/config.rs` reads `MA_URL` and `MA_TOKEN` (both or neither).
  - `crates/app/src/lib.rs` builds one `MusicAssistantProvider`, spawns its loop, and hands it to `PlayerMonitor::new(providers)` once.
  - The supervisor (`crates/app/src/supervisor.rs`) already swaps the device through a `watch::Receiver<DeviceSlot>`, but it has nothing for providers.
- **The provider polls Music Assistant's HTTP API.** It sends `POST {url}/api` with `{command, args}` and a bearer token. It has no websocket and no auth commands. A 401 counts the same as unreachable.
- **Settings:**
  - Settings are one JSON document in SQLite (`DOCUMENT_VERSION = 1`, `deny_unknown_fields`). Migrations are versioned by `user_version` (0001 settings, 0002 admin).
  - The `.env` import runs only when no document exists. Every install that ran DEV-6 already has one, so the Music Assistant import needs another trigger.
- **Admin API and app:**
  - The API follows one pattern: session cookie, JSON only, `{reason, error}` problems, and per-field `{errors:[{field, message}]}`.
  - The app's `PlayerPicker` (discovery list, typed address, test, stale answers dropped) is the pattern to follow.
- **Discovery:** BluOS discovery wraps `mdns-sd` behind the `PlayerDiscovery` port, with the service type hard-coded to `_musc._tcp`.
- **Music Assistant 2.10 behaviour** (tested 2026-12-26):
  - `POST /auth/login` with `{"credentials": {"username", "password"}}` returns a session token.
  - The command `auth/token/create` with `{"name"}` returns a long-lived token.
  - A user with the role **user** can call every command the provider uses.

## Goals / Non-Goals

**Goals:**
- Keep one shape for every outgoing secret, so the smart plug (DEV-69) can reuse it without a new migration.
- Swap the Music Assistant provider exactly like the device: through the supervisor and a watch channel.
- Keep crypto and HTTP out of `domain` and `application`.

**Non-Goals:**
- Key rotation. The key version is stored, and only version 1 exists.
- A health or status view of the connection (DEV-68).
- Hiding the key from someone who can read the whole data volume. The default key file sits next to the database. `JUKELIGHT_SECRET_KEY` is how to keep them apart, and the docs say so.

## Decisions

### 1. Secrets live in their own table, not in the settings document

- **Migration `0003_secrets.sql`:** `secrets(name TEXT PRIMARY KEY, key_version INTEGER NOT NULL, nonce BLOB NOT NULL, ciphertext BLOB NOT NULL, updated_at INTEGER NOT NULL)`.
- **Names are fixed strings** from a `SecretName` enum in `application`. Only `music-assistant/token` exists now.
- **Associated data** is `b"jukelight-secret-v1\0" + name`, so a value copied to another row fails to decrypt (spec: "A value moved to another name").
- **Alternatives:**
  - An encrypted field inside the JSON document. Rejected: every settings save would re-encrypt it, and it would mix write-only values with values the API returns.
  - A separate secrets file. Rejected: two stores to keep in step, and no transactions.

### 2. Encryption in `adapter-sqlite`, behind an application port

- **Port in `application/src/ports.rs`:**
  - `trait SecretStore { fn get(&self, name) -> Result<SecretValue, SecretError>; fn put(&self, name, &Secret); fn remove(&self, name); }`
  - `SecretValue` is `Set(Secret)`, `NotSet` or `Unreadable`.
  - `Secret` wraps a `String`, debug-prints `[redacted]`, and is zeroed on drop (`zeroize`).
- **`adapter-sqlite/src/secrets.rs`** implements it with `aes-gcm` (`Aes256Gcm`, a 96-bit nonce from `getrandom` for each `put`). It holds a `SecretKey { version: 1, bytes: [u8; 32] }`.
- **The SQLite contract** gets a `secret_store_contract` in `application::testing::contract`, with an in-memory fake for application tests (same pattern as the settings and admin repositories).
- **Alternatives:**
  - Encrypting in `application`. Rejected: that pulls a crypto crate into the application layer, and the dependency rule keeps IO and libraries in adapters.
  - `ring` or `aws-lc-rs`. They're already in the lock file through rustls, but `aes-gcm` is the RustCrypto crate named in DEV-67, pure Rust, MIT/Apache-2.0, and easy to review.

### 3. Key loading in `app`, right after the data folder check

- **Order:** `JUKELIGHT_SECRET_KEY` (standard base64 of 32 bytes; anything else stops start, naming the variable) first. Otherwise `DATA_DIR/secret.key` holding 32 raw bytes.
- **When:** `Database::open` checks the data folder and runs the migrations, then the key loads, before anything reads or writes a secret. Loading the key first would report a missing data folder as a key file problem, and the spec ("Unusable data folder") wants it named as `DATA_DIR`. The migrations touch no secret, so nothing is lost by the order (found in review, #70).
- **A missing key file** is written to a temporary owner-only file (mode 0600), synced, then published with a hard link, which never replaces an existing key. So `secret.key` either holds a whole key or doesn't exist, and two starts can't race (found in review, #70: writing the final file directly could leave it empty). A key file of the wrong length, or one that can't be read, stops start, naming the file.
- **Wrong permissions** on an existing key file (anything readable by group or others) log a warning and don't stop start, because a volume restored from a backup may lose the mode.
- **Alternatives:** deriving the key from the admin password. Rejected: Jukelight must read the token at start, before anyone logs in.

### 4. The Music Assistant address joins the settings; document version 2

- **Domain:**
  - `Settings` gains `music_assistant: Option<MusicAssistantAddress>`, and `SettingsChange` gains `music_assistant: Option<Option<…>>`.
  - The address is an `http` or `https` URL with a host. It has no user name or password.
  - The checks move from `ClaimRule::new` into `domain`. The adapter uses the checked address.
- **SQLite:** `DOCUMENT_VERSION` becomes 2 with a `musicAssistant` field. A version 1 document still loads (as "no Music Assistant connection"), and its version is the trigger for the one-time import (decision 5). Saving always writes version 2.
- **Settings API:** the address isn't part of `SettingsDto` or `SettingsChangeDto`. It changes only through the Music Assistant routes (decision 7), because an address without a tested token makes no sense.
- **Alternatives:** keeping the address in the secrets table. Rejected: it isn't secret, and the claim rule needs it next to the other settings.
- **Names (an exception to the vendor-terms rule):** `domain` gains `MusicAssistantAddress`, `Settings::music_assistant` and `SettingField::MusicAssistantAddress`. `application` gains `SecretName::MusicAssistantToken`, `MusicAssistantConnection` and `stored_before_music_assistant`. These name Music Assistant as a product the admin connects, not its API's field names, which still stop at the adapter. A neutral name such as "session source address" was considered and rejected: there is exactly one such connection, the admin app and the specs call it Music Assistant, and a neutral name would hide what the setting is. `.coderabbit.yaml` records the exception for both crates (found in review, #70).

### 5. The one-time import keys off the document version

- **Empty data folder:** the seed includes `MA_URL` and `MA_TOKEN` (both valid, or neither, with one warning naming both). The settings and the token are stored together at the first save.
- **A version 1 document:** only the Music Assistant pair is imported: the token is stored, then the document is saved as version 2. This happens in `app::settings::open`, where the database and the secrets meet, not in `SettingsService`. From then on, `MA_URL` and `MA_TOKEN` join `SEED_VARIABLES` for the "set but ignored" log.
- **Order of writes:** the token is stored before the document that names the address. A crash in between leaves a token without an address, which counts as not connected, and the next start imports again (still version 1).
- **Alternatives:** a separate "imported" marker row. Rejected: the version bump already says exactly that.

### 6. A provider slot in the supervisor

- **The monitor:** `PlayerMonitor::with_provider_slot` follows a `watch::Receiver<ProviderSlot>` beside its fixed providers (the fake player's). `ProviderSlot` is the one replaceable provider, or none. On a change the monitor listens to the new provider's updates first, then tells it about the device, then rebuilds, so a change right after the rebuild isn't missed (found in review, #70).
- **One value for the connection:** `MusicAssistantConnection` announces `Option<Connection>` (the address and its readable token) on one `watch` channel, only after both are stored. The supervisor follows that channel alone, so it never pairs a new address with the old token (found in review, #70).
- **The supervisor** builds a new `MusicAssistantProvider` (or none) whenever the announced connection changes. It keeps the polling task's abort handle and aborts the old task first, so a poll waiting for an answer stops at once instead of going on to its next request (found in review, #70). It logs "the Music Assistant token changed" when the announced token differs, whichever change woke it.
- **Alternatives:** a `SwitchingProvider` that implements `SessionProvider` and delegates to an inner provider behind a lock. Rejected: it hides the swap from the monitor, and the monitor then can't drop the old session's content at once. The watch channel matches `DeviceSlot`, which the reviews of DEV-6 already checked.

### 7. Login, test and discovery behind three ports; the admin routes

- **Application ports**, named for Music Assistant because the capability is about it:
  - `MusicAssistantLogin::create_token(address, username, password) -> Result<Secret, LoginError>`, where `LoginError` is `WrongCredentials`, `NotAllowed`, `NoAnswer` or `NotMusicAssistant`.
  - `MusicAssistantProbe::test(address, &Secret) -> Result<ServerInfo, TestError>`.
  - `MusicAssistantDiscovery::discover(wait) -> Vec<FoundServer>`.
- **`adapter-music-assistant`** implements them with the existing `reqwest` client (no redirects, 5 s timeout, the same as the BluOS probe since #65).
  - Recognising a server uses `GET {url}/info`, which Music Assistant answers without a token with its `server_version`. It's checked against a recorded response before relying on it.
  - The token check runs the `providers` command.
- **Discovery** uses `mdns-sd` with `_mass._tcp.local.`. The browse loop is a small copy of the BluOS adapter's: adapters don't depend on each other, and a shared crate for about 30 lines isn't worth it. The announcement filter stays pure, tested on announcements with the fields Music Assistant 2.10.6 announces. A server is listed by the `name` in its TXT record (or else its instance name), at its lowest IPv4 address and announced port.
- **`application::MusicAssistantConnection`** (a service, its storage part built in layer 1) ties them together:
  - `store(address, token)` and `remove()` write the settings document and the token in one SQLite transaction, through the `SettingsWithSecret` port, under the settings service's lock. A failed write keeps the previous connection, stored and announced (found in review, #70).
  - Layer 2 adds `connect(address, Credentials::Login{..} | Credentials::Token(..))`, which gets or creates a token, tests it, then calls `store`.
  - `status()` returns `{ address, token: Set | NotSet | Unreadable }`.
  - Writes are serialised by a lock, so two connects can't interleave.
- **Routes in `adapter-http/src/admin.rs`**, with the same session and JSON checks as the rest:

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/v1/admin/music-assistant` | | `{address, token: "set"\|"not-set"\|"unreadable"}` |
| GET | `/api/v1/admin/music-assistant/servers` | | `{servers:[{name, address}]}` |
| POST | `/api/v1/admin/music-assistant` | `{address, username, password}` or `{address, token}` | the status above |
| DELETE | `/api/v1/admin/music-assistant` | | the status above |

  - A failed connect answers 422 `{reason: "no-answer"|"not-music-assistant"|"wrong-credentials"|"not-allowed"|"token-refused", error}`, or a field error for an invalid address.
  - Request bodies are never logged. The password and the token are moved into `Secret` while the JSON is parsed.
- **Alternatives:** a separate "test" route, as for players. Rejected: testing without storing would mean sending the password twice. Connect tests first and stores nothing on failure.

### 8. Admin app: one `MusicAssistant` view for the wizard and the settings page

- **`views/MusicAssistant.tsx`:** the server list (from `/servers`), a typed address, and a choice of "Log in" (username and password) or "Paste a token".
  - It shows errors by `reason`.
  - It empties the password and token fields after every attempt.
  - It drops stale answers with the same counter as `PlayerPicker`.
- **The wizard** shows it after the player step, marked as optional, with "Skip". The step counter becomes "Step N of 3".
- **The settings page** adds a Music Assistant section with the address, "Token set" (or "Token can't be read"), "Connect again" and "Disconnect".
- **Texts** go through `t()` in `messages/en.ts`. The pseudo-locale test covers the new view.
- **Alternatives:** a separate view for the wizard and for the settings page, as `ChoosePlayer` and the settings page's player section once were. Rejected: the two would need the same server list, address check, login and token form, error texts and stale-answer handling, and they would drift apart. `PlayerPicker` already showed that one view, given what to do after success, serves both places (found in review, #70).

### Tests per layer

- **Domain unit:** the Music Assistant address (scheme, host, user info, trailing slash) and the settings change that sets or clears it.
- **Application with fake ports:**
  - `MusicAssistantConnection`: connect by login or by token, each failure reason, disconnect, unreadable token, a connect overtaken by a disconnect.
  - `SettingsService`: the import from a version 1 document and from an empty folder.
  - The supervisor's provider swap, with a fake provider that counts requests.
- **Port contract suites:** `secret_store_contract` (put, get, replace, remove, unreadable under another name or key), run against the in-memory fake and SQLite.
- **Adapter fixtures:**
  - SQLite: version 1 to 2 documents, a database file that holds no plain token, a value moved between rows, another key.
  - Music Assistant: recorded `/auth/login`, `auth/token/create`, `/info` and `providers` answers (200, 401, other server), mDNS announcements, and log capture for every failure path (no password or token).
  - App: key loading (env, new file mode 0600, a damaged file, a bad variable), `MA_*` warnings.
- **HTTP:** every route with and without a session, JSON only, the answer never containing the token, and the 422 reasons.
- **Admin app:**
  - Vitest and Testing Library: the view in the wizard and on the settings page, the skip, each error, password fields emptied, the pseudo-locale.
  - Playwright: the wizard against the fake backend.
  - The kiosk doesn't change, so there are no new kiosk screenshots.

## Risks / Trade-offs

- **[Risk] The default key file sits in the same volume as the database**, so a copy of the whole volume reveals the token. → The spec only promises "the database alone". The docs say to set `JUKELIGHT_SECRET_KEY` (for example from a Docker secret) to keep them apart, and that neither `jukelight.db` (it holds the admin's password hash, the player's address and your speaker names) nor `secret.key` may be shared in a bug report; logs may, as they name no value (found in review, #70).
- **[Risk] Losing the key makes the token unreadable.** → Jukelight keeps running, logs it, and the admin app asks to connect again (spec: "A secret that can't be read"). Nothing else depends on the key.
- **[Risk] Connecting again leaves the old "Jukelight" tokens in Music Assistant.** → This is a non-goal for now. The docs say where to remove them. A later change can store the token's id and revoke the old one.
- **[Risk] `/info` or the login format differs in other Music Assistant versions.** → Recorded responses from 2.10 pin the behaviour. A failure is reported as "not Music Assistant" or "wrong credentials", and pasting a token still works.
- **[Trade-off] The provider loop restarts on every connection change**, losing its poll state. → It re-reads everything on the next poll (2 s), which the live-change requirement allows.
- **[Risk] Upgrade and downgrade:** an older Jukelight refuses a version 2 document ("unknown version"). → The README's upgrade note says that going back means restoring the volume from before the upgrade. Same as DEV-6.

## Migration Plan

1. **Deploy:** `docker compose up --build -d`.
   - Migration 0003 creates `secrets`, and `secret.key` is created.
   - The version 1 document is read, `MA_URL` and `MA_TOKEN` are imported, and the document is saved as version 2.
   - The log names the import (without values). On the next start it lists `MA_URL` and `MA_TOKEN` as ignored.
2. **Check:** the kiosk shows Music Assistant playback as before, and the admin app shows the address with "Token set".
3. **Then** remove `MA_URL` and `MA_TOKEN` from `.env`.
4. **Rollback:** restore the data volume from before the upgrade and check out the previous version. Without the backup, delete the volume and set Jukelight up again from `.env`, which still holds `MA_URL` and `MA_TOKEN` until step 3.

## Open Questions

None left. The one about `/info` was settled in layer 2 (task 2.1, 2026-12-31): Music Assistant 2.10.6 answers `GET /info` without a token, with `server_version` and `server_id`. `POST /api` and `POST /auth/login` without credentials answer 401. Its `_mass._tcp` announcement carries the same fields in its TXT record, on port 8095.
