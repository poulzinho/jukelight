## ADDED Requirements

### Requirement: Plug settings from Jukelight
When `JUKELIGHT_AGENT_TOKEN` is set, the agent SHALL ask Jukelight for its
plug settings before each switch of the power, with that token, waiting at
most 3 seconds, and use the answer. It SHALL keep the last answer in
memory only, and use it when Jukelight doesn't answer. An answer without a
plug SHALL clear the settings it kept. If Jukelight refuses the token, the
agent SHALL log this once and keep its last plug settings. Any other
failure (no answer, an answer that breaks off, another status) SHALL keep
the last plug settings too, and the agent SHALL log it once, with its
reason, until a complete answer arrives. Without the token, the agent SHALL
not ask, and has no plug settings.

#### Scenario: Plug settings before a switch
- **WHEN** the agent token is set, Jukelight has a Shelly plug at 192.168.1.60, and the stream sends the decision on
- **THEN** the agent asks for its plug settings with the token, then switches that plug on

#### Scenario: Jukelight gone, the last settings kept
- **WHEN** the agent received plug settings, then Jukelight stops answering and the decision changes to off
- **THEN** the agent switches the plug off with the settings it received last

#### Scenario: Plug removed in the admin app
- **WHEN** the agent received plug settings, then Jukelight answers that there is no plug, and the decision changes
- **THEN** the agent doesn't switch any plug

#### Scenario: No agent token
- **WHEN** `JUKELIGHT_AGENT_TOKEN` isn't set and the stream sends the decision on
- **THEN** the agent doesn't ask for plug settings, and only switches the outputs (and runs the commands, when configured)

### Requirement: Switch a Shelly plug
With plug settings for a Shelly plug, and no power commands configured,
the agent SHALL switch the plug with every switch, after switching the
outputs, as it would run a power command: it SHALL send
`GET http://<address>:<port>/rpc/Switch.Set?id=0&on=true` (or `on=false`;
an IPv6 address in brackets; the port from `PLUG_PORT`, default 80) with
digest authentication as `admin` and the plug password, waiting at most 5
seconds. Only an answer with status 200 SHALL count as done; anything else
fails, and is retried and logged as "Retry a failing power command" says.
The password SHALL NOT appear in any command line, file or log line.

#### Scenario: Switch the plug on
- **WHEN** the agent has plug settings for a Shelly plug at a local address with the password "example-plug-password", and the stream sends the decision on
- **THEN** the plug receives `Switch.Set` with `id=0` and `on=true`, authenticated by digest as `admin`

#### Scenario: Wrong password
- **WHEN** the plug refuses the password with 401 and the retry interval is 1 second
- **THEN** the agent logs the failure once and tries again after 1 and then 2 seconds, not faster

#### Scenario: The password stays out of sight
- **WHEN** the agent switches the plug
- **THEN** no command line the agent runs, no file it writes and no line it logs holds the password

## MODIFIED Requirements

### Requirement: Fail-safe without the backend
When the agent cannot reach the backend for the fail-safe period (default
10 minutes, configurable), it SHALL switch the outputs off once, then switch the power off as
it would for the decision off (with the power-off command, or the plug
from the last plug settings it received), and keep retrying. When the
backend answers again, its decision applies.

#### Scenario: Backend unreachable
- **WHEN** the fail-safe period is 2 seconds and the backend has been unreachable for 3 seconds
- **THEN** the agent has run `swaymsg "output * power off"` once

#### Scenario: Backend unreachable with a power-off command
- **WHEN** a power-off command is configured, the fail-safe period is 2 seconds and the backend has been unreachable for 3 seconds
- **THEN** the agent has run `swaymsg "output * power off"` and then the power-off command, once each

#### Scenario: Backend back after the fail-safe
- **WHEN** the agent switched the outputs off by fail-safe and the backend comes back with the decision on
- **THEN** the agent runs `swaymsg "output * power on"`

#### Scenario: Backend unreachable with plug settings
- **WHEN** the agent received plug settings for a Shelly plug, then the backend stays unreachable for the fail-safe period
- **THEN** the agent switches the outputs off and switches the plug off with the last plug settings

### Requirement: Run the power commands
When a power-on command or a power-off command is configured, the agent
SHALL run it with every switch, whatever plug settings Jukelight has, after switching the outputs: the power-on
command after switching the outputs on, the power-off command after
switching them off, also when switching the outputs failed (the monitor's
power doesn't depend on sway). Without these commands, the agent SHALL
switch the plug from the plug settings when it has them (see "Switch a
Shelly plug"), and otherwise only switch the outputs. When both the
commands and plug settings are there, the agent SHALL log once that it
ignores the plug settings.

#### Scenario: Switch on with a power-on command
- **WHEN** a power-on command is configured and the stream sends the decision on
- **THEN** the agent runs `swaymsg "output * power on"` and then the power-on command

#### Scenario: Switch off with a power-off command
- **WHEN** a power-off command is configured and the stream sends the decision off
- **THEN** the agent runs `swaymsg "output * power off"` and then the power-off command

#### Scenario: No power commands
- **WHEN** no power commands are configured and the stream sends the decision on
- **THEN** the agent runs only `swaymsg "output * power on"`

#### Scenario: Commands win over plug settings
- **WHEN** a power-on command is configured, Jukelight has plug settings for a Shelly plug, and the stream sends the decision on
- **THEN** the agent runs the power-on command, doesn't switch the plug, and has logged once that it ignores the plug settings
