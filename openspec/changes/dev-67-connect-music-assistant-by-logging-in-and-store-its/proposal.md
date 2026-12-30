# DEV-67: Connect Music Assistant by logging in, and store its token encrypted

A stack of three layers, one Linear sub-issue of DEV-67 each:

1. **DEV-77:** encrypted secrets, the stored Music Assistant connection, the
   one-time import from `.env`, and reconnecting without a restart.
2. **DEV-78:** logging in to Music Assistant, finding its servers, and the
   admin API for the connection.
3. **DEV-79:** the admin app's Music Assistant step and settings section,
   the docs, and the acceptance on the reference host.

Part of roadmap step 4 (finished kiosk and admin).

## Why

Since DEV-6, everything about Jukelight is set up in the admin app except
Music Assistant. Connecting it still means creating a long-lived token in
Music Assistant by hand, copying it into `.env` and restarting the
container. The token then sits in plain text in `.env`.

Tests on Music Assistant 2.10 (2026-12-26) showed that Jukelight can do
this itself: a username and password give a session, and that session can
create a long-lived token. A Music Assistant user with the role **user**
(not admin) can call every command Jukelight needs.

## What Changes

- **Encrypted secrets:** Jukelight keeps outgoing secrets, starting with
  the Music Assistant token, encrypted in its database (AES-256-GCM, a
  fresh nonce per value, a key version, and the secret's name bound to the
  value). The key is kept outside the database: in `JUKELIGHT_SECRET_KEY`,
  or in a `secret.key` file that Jukelight creates on its first start,
  next to the database, readable only by its owner. The database alone
  never reveals a token.
- **Stored Music Assistant connection:** the server's address is stored
  with the other settings, and its token as an encrypted secret. Changing
  or removing the connection starts, replaces or stops following Music
  Assistant without a restart.
- **`.env` is imported once:** on the first start of this version,
  `MA_URL` and `MA_TOKEN` move into the database, the token encrypted, so
  current installs keep working. After that both are ignored, and each one
  still set is logged by name. **BREAKING** for anyone who changes them in
  `.env` after the upgrade: the change no longer applies.
- **Logging in:** the admin app asks for the Music Assistant username and
  password once. Jukelight logs in, creates a long-lived token named
  "Jukelight" and stores it. The password is never stored. Pasting a token
  stays possible.
- **Finding servers:** Music Assistant servers that announce themselves
  over mDNS are listed; typing an address is the fallback.
- **Write-only token:** the admin API and the admin app show only whether
  a token is set. A token never appears in a response, a log line or a
  URL.
- **Admin app:** an optional Music Assistant step in the first wizard
  (after the player), and a Music Assistant section on the settings page:
  connect, connect again, or disconnect.
- **Docs:** recommend a dedicated, non-admin Music Assistant user; explain
  the secret key and how to keep it apart from the database; say which
  files may be shared in a bug report.

### Non-goals

- Showing whether Music Assistant is reachable right now, or why not: that
  is the status page (DEV-68).
- The smart plug's settings: DEV-69 reuses the encrypted secrets built
  here.
- Changing the key, or encrypting existing values again under a new key.
  The stored key version leaves room for it later.
- Removing Jukelight's old tokens from Music Assistant when it connects
  again. They stay listed in Music Assistant, where they can be removed.
- More than one Music Assistant server, or Music Assistant users with
  other login methods than the built-in one.

## Capabilities

### New Capabilities

- `secrets`: outgoing secrets encrypted at rest, the key and where it
  comes from, what happens when a secret can't be read, and that secrets
  never leave Jukelight through its API or logs.

### Modified Capabilities

- `configuration`: the Music Assistant connection becomes a stored setting;
  `MA_URL` and `MA_TOKEN` are imported once and then ignored, and leave
  the list of settings that stay in the environment; the new
  `JUKELIGHT_SECRET_KEY` stays in the environment; a changed connection
  applies without a restart.
- `session-music-assistant`: the provider follows the stored connection
  and is replaced when it changes; logging in to create a token; finding
  servers over mDNS.
- `administration`: the admin API for the Music Assistant connection, the
  optional wizard step, and the settings page's Music Assistant section.

## Impact

- **Crates:**
  - `domain`: the Music Assistant address in `Settings`.
  - `application`: a secrets port, the connection service, and ports for
    logging in and finding servers.
  - `adapter-sqlite`: a `secrets` table, settings document version 2, and
    AES-256-GCM through the `aes-gcm` crate (MIT or Apache-2.0).
  - `adapter-music-assistant`: login, token creation, server discovery,
    and a provider that can be replaced.
  - `adapter-http`: the admin routes.
  - `app`: key loading, the import, and a Music Assistant slot in the
    supervisor.
- **Admin app:** a Music Assistant view used by the wizard and the
  settings page; new texts.
- **Data folder:** a new `secret.key` file next to `jukelight.db`, unless
  `JUKELIGHT_SECRET_KEY` is set.
- **Docs:** README, `.env.example`, `docs/reference-setup.md`.
