# DEV-69: Let the display agent get its plug settings from Jukelight

A stack of three layers, one Linear sub-issue of DEV-69 each:

1. **DEV-80:** the stored plug settings, the agent token, and the endpoint
   that gives the display agent its plug settings.
2. **DEV-81:** testing the plug, the admin API, and the admin app's smart
   plug and display agent sections.
3. **DEV-82:** the display agent switching the plug with those settings,
   the docs, and the acceptance on the reference host.

Part of roadmap step 4 (finished kiosk and admin).

## Why

Since DEV-67, everything about Jukelight is set up in the admin app except
the smart plug. Setting it up still means writing two files on the host by
hand: a curl credentials file with the plug's password, and two shell
commands with the right quoting. That takes an SSH session and care, and
the password sits in a file on the host.

The display agent must keep switching the plug itself. If Jukelight's
backend switched the plug, a crashed backend would leave the monitor on,
and the agent's fail-safe exists for exactly that case.

## What Changes

- **Plug settings in the admin app:** a smart plug section with the plug's
  type, address and password. The first and only type is **Shelly Gen 2 or
  later**. Jukelight encrypts and stores the password with the secrets
  store from DEV-67. The password is write-only: the admin app shows only
  whether it is set.
- **Test plug:** reads the plug's `/shelly`, which needs no password, and
  says whether it is a Shelly of generation 2 or later and whether its
  authentication is on. The backend never switches the plug.
- **An agent token:** the admin app creates a token for the display agent
  and shows it once, to copy into the agent's private settings file on the
  host. Jukelight keeps only its hash. Creating a new one replaces the old.
- **An endpoint for the agent:** the agent fetches its plug settings,
  password included, from Jukelight. Jukelight answers only with the agent
  token, and only to requests from the machine it runs on, the same check
  that guards the setup code. This is the one place a stored secret leaves
  Jukelight: to the agent that uses it.
- **The agent switches the plug itself:** with the settings from Jukelight,
  it switches a Shelly plug (`Switch.Set`, digest authentication as
  `admin`). The password never appears on a command line or in a file. It
  keeps the last settings in memory, so the fail-safe can still switch the
  plug off while Jukelight is unreachable. The retry backoff stays, so a
  plug that refuses the password isn't kept locked.
- **The commands keep working:** `POWER_ON_COMMAND` and `POWER_OFF_COMMAND`
  work as before, for other plugs and setups. When they are set, they win
  over the plug settings from Jukelight, and the agent logs once that it
  ignores those.
- **Docs:** setting the plug up in the admin app, and moving from the
  commands and the credentials file to it.

### Non-goals

- Other plug types. The plug type is a setting, so more can follow.
- Checking the plug's password from the backend. Shelly's digest
  authentication would need its own implementation there; the agent's log
  says when the plug refuses the password.
- More than one display agent, or an agent on another machine: the agent
  endpoint answers only on the machine Jukelight runs on, as the reference
  setup has it.
- Keeping the plug settings on the host's disk. After a host restart
  without Jukelight, the agent has no plug settings until Jukelight answers.

## Capabilities

### New Capabilities

- `plug`: the smart plug's settings, testing a plug, and the endpoint that
  gives the display agent its plug settings.

### Modified Capabilities

- `secrets`: the agent endpoint is the one place a stored secret leaves
  Jukelight; the plug password joins the stored secrets.
- `configuration`: the plug's type and address become stored settings.
- `administration`: the admin API routes and the settings page's sections
  for the plug and the agent token.
- `display-agent`: fetching the plug settings with the agent token,
  switching a Shelly plug, which wins when both the commands and the plug
  settings are there, and the fail-safe with the last settings.

## Impact

- **Crates:**
  - `domain`: the plug's type and address in `Settings`.
  - `application`: `SecretName::PlugPassword`, the plug service, the agent
    token service and its repository port, and a plug probe port.
  - `adapter-sqlite`: migration 0004 for the agent token's hash.
  - A new `adapter-shelly`: testing a plug through `/shelly`.
  - `adapter-http`: the admin routes, and `GET /api/v1/agent/plug`.
  - `app`: wiring.
- **Admin app:** two settings page sections, and new texts.
- **Display agent:** `host/display-agent/jukelight-display-agent` gains
  `JUKELIGHT_AGENT_TOKEN`, fetching the settings, and switching a Shelly
  plug; its tests in `crates/app/tests/display_agent.rs`.
- **Docs:** README and `docs/reference-setup.md`.
