## 1. Plug settings, the agent token and the agent endpoint (stack layer 1, DEV-80: domain, application, SQLite adapter, HTTP, app)

- [x] 1.1 The plug in the domain. Write failing domain tests for `PlugAddress` (the player's host rules, no port, a value-free reason) and for a settings change that sets, keeps and clears the plug. Then add `Plug`, `PlugKind::ShellyGen2` and `PlugAddress`, and `plug` to `Settings` and `SettingsChange`. Verify with `cargo test -p jukelight-domain`.
- [x] 1.2 Settings document version 3. Extend the settings contract with a plug. Write failing SQLite tests: the plug is saved and loaded, and documents of versions 1 and 2 still load without a plug. Then bump `DOCUMENT_VERSION`. Verify with `cargo test -p jukelight-adapter-sqlite`.
- [x] 1.3 The plug settings service. Add `SecretName::PlugPassword`. Write failing application tests for `PlugSettings`: store with a password, store without one (the stored password stays), remove, an unreadable password, and `for_agent`. Then the service, using `SettingsWithSecret`. Verify with `cargo test -p jukelight-application`.
- [x] 1.4 The agent token. Write `agent_token_repository_contract` and an in-memory fake, and failing application tests for `AgentTokens`: create, replace (the old token no longer works), check, and status. The log line "the agent token changed" is written by the admin route that creates the token, so task 2.3 checks it. Then migration `0004_agent_token.sql`, the SQLite repository and the service. Verify with the application and SQLite tests.
- [x] 1.5 The agent endpoint. Write failing HTTP tests for every "Plug settings for the display agent" scenario, and for a request behind a proxy (403). Then add `GET /api/v1/agent/plug` with the "from this machine" check and the bearer token, and wire the services in `app`. Verify with `cargo test -p jukelight-adapter-http` and the app tests.
- [x] 1.7 CodeRabbit on #73: the agent endpoint test checked for an unrelated base64 string, so a refused answer holding the encoded password would still pass. Check for the encoded and the plain password, computed from the fixture.
- [x] 1.8 CodeRabbit on #73: passive comments on the agent token (migration 0004, `agent_token.rs`). Say who does what.
- [x] 1.9 CodeRabbit on #73: `PlugSettings::for_agent` read the plug and the password in two steps, so it could pair one plug with another's password. Read both under the lock that writes take.
- [x] 1.10 CodeRabbit on #73: `PlugKind::ShellyGen2` names Shelly in `domain` and `application`, with no recorded exception to the vendor-term rule. Record a Shelly exception in `.coderabbit.yaml` and design.md, as for Music Assistant.
- [x] 1.11 CodeRabbit on #73: the plug address is stored without brackets, so an IPv6 address written straight into a URL breaks it. Say in the design and in the `plug` and `display-agent` specs that the probe and the switch URLs put an IPv6 address in brackets.
- [x] 1.12 CodeRabbit on #73: passive and long sentences in proposal.md, the administration requirement on the agent token, and the display agent's refused-token sentence. Name the actor, and split the long sentence.
- [x] 1.13 CodeRabbit on #73, after 1.9: `status()` still read the plug and the password without the lock, so a concurrent removal could report a plug with no password. Read under the lock there too; `store` and `remove`, which hold it, use an unlocked helper.
- [ ] 1.6 Verify the layer: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, and the kiosk's and admin app's lint, typecheck and tests. Open the pull request and check that CI passes.

## 2. Testing the plug, the admin API and the admin app (stack layer 2, DEV-81: Shelly adapter, application, HTTP, admin app)

- [x] 2.1 Record the reference plug's `/shelly` answer into `fixtures/raw/` (git-ignored), and commit only a scrubbed copy with example values. Add a Gen 1 answer from Shelly's public API documentation, with example values.
- [x] 2.2 Testing a plug. Create `crates/adapter-shelly`. Write failing tests for every "Testing a plug" scenario, against a local server with the fixtures, plus a redirect that isn't followed and a 5 s timeout. Then add the `PlugProbe` port and `ShellyProbe`. Check the new crate with `cargo deny check`. Verify with `cargo test -p jukelight-adapter-shelly`.
- [x] 2.3 The admin routes. Write failing HTTP tests for every new "Admin API" scenario, for the plug and agent token routes without a session and without JSON, for the test's 422 reasons, for an invalid address as a field error, that no admin answer holds the password, and that creating a token logs "the agent token changed" without it. Then add the routes and wire them in `app`. Verify with `cargo test -p jukelight-adapter-http` and the app tests.
- [x] 2.4 The admin app. Add the routes to the fake backend and `api.ts`. Write failing component tests for "Test the plug", "Password left unchanged" and "The agent token shows once", plus removing the plug, each test failure, and the pseudo-locale for both sections. Then build the smart plug and display agent sections, with every text through `t()`. Verify with the admin app's lint, typecheck and unit tests.
- [x] 2.5 Extend the Playwright tests: test a plug address, save the plug with a password, create an agent token, and check the agent endpoint with it. Jukelight tests a plug on port 80, where a fake can't listen on a test machine without root, so the browser test covers a test that finds nothing; the unit and adapter tests cover a Shelly that answers. The older "refused value" test now asks for the exact "Save" button. Verify with `npx playwright test` in `web/admin`.
- [ ] 2.6 Verify the layer (as 1.6). Open the pull request and check that CI passes.

## 3. The display agent, the docs and the acceptance (stack layer 3, DEV-82: host, docs, reference host)

- [x] 3.1 Plug settings in the agent. Write failing agent tests, against a local backend that also serves `/api/v1/agent/plug`, for every "Plug settings from Jukelight" scenario. Then ask for the settings in `power()` with `curl --config -` and keep them in shell variables. Verify with `cargo test -p jukelight --test display_agent` and shellcheck.
- [x] 3.2 Switching a Shelly plug. Write failing agent tests against a local fake Shelly that checks digest authentication, for every "Switch a Shelly plug" scenario, "Backend unreachable with plug settings", and "Commands win over plug settings". Use a `curl` wrapper on `PATH` that records each argument list, to check that the password and the token never appear. Then give the retry loop a switch function, and add the Shelly switch. The agent gains `PLUG_PORT` (default 80), because the stored address has no port and a fake plug can't listen on 80 in the tests. Verify with the agent tests and shellcheck.
- [x] 3.3 Update the docs:
  - `docs/reference-setup.md` section 7: set the plug up in the admin app; create the agent token; add `JUKELIGHT_AGENT_TOKEN` to `display-agent.env`; move from the commands and `plug.netrc`; the agent's log lines.
  - The agent's settings table.
  - README.
  - Check every command in the changed sections against the code.
- [x] 3.4 Acceptance on the reference host:
  - Back up the volume, then upgrade.
  - Set the plug in the admin app (the test shows a Gen 3 with authentication on), create an agent token, and put it in `display-agent.env`.
  - Install the new agent, and remove the commands and `plug.netrc`.
  - The plug switches with playback.
  - Stop Jukelight: the fail-safe switches the plug off with the last settings.
  - Put the commands back: they win, and the log says so once. Then remove them again.
  - Check the process list and journal for the password and the token.
  - Record the results on DEV-69.
- [x] 3.6 CodeRabbit on #75 (fix before merging): a newer switch killed only the retry loop's helper shell, not the `curl` or command it started, so a late "on" could land after a newer "off", also with the power commands. Stop the whole tree of the older switch and wait for it before starting the next. Test: a slow power-on command stopped by a newer off never finishes.
- [x] 3.7 CodeRabbit on #75: a plug password with a line break split curl's config line, and curl printed the rest in its error, into the journal. Write line breaks as `\n` escapes in the config line. Test: a password with a line break switches the plug and never reaches the log.
- [x] 3.8 CodeRabbit on #75: an answer with status 200 whose body broke off replaced the kept settings. Keep them unless curl succeeded. Test: a cut-off answer keeps the last settings.
- [x] 3.9 CodeRabbit on #75: other failures to get the plug settings (403 from another address, a storage error) were silent. Log each kind once with its status, saying for 403 to use `localhost` in `JUKELIGHT_URL`, and keep the settings. Test: a 403 is logged once.
- [x] 3.10 CodeRabbit on #75: with only one power command set, the other direction fell back to the plug. When either command is set, use commands for both directions, and do nothing for a direction without one. Test: only a power-on command, and the plug is never switched.
- [x] 3.11 CodeRabbit on #75: the guide didn't say how a corrected plug password takes effect, and the README used a passive sentence. Say to restart the agent after correcting the password, and reword the README.
- [x] 3.12 Found in CI on #75: the IPv6 agent test sometimes found no switch. The test's check for secrets read every file in the agent's temporary folder, including the agent's stream pipe, and reading the pipe blocked until the agent wrote to it again. Read regular files only, and show what was seen when no switch is found.
- [ ] 3.5 Verify the layer (as 1.6). Open the pull request and check that CI passes.
