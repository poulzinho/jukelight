# configuration Specification

## Purpose

Jukelight's settings: which ones are stored and changed in the admin app,
which stay in the environment, their defaults and limits, the one-time
import from the environment, and how changes apply while Jukelight runs.

## Requirements

### Requirement: Stored settings
Jukelight SHALL store these settings in its data folder, so they survive
restarts:

- the player's address (a host name of letters, digits, `.`, `-` and
  `_`, or an IP address) and port (default 11000), or no player;
- the grace period, in whole minutes from 0 to 1440 (default 10);
- the audio input limit, in whole minutes from 0 to 1440 (default 90);
- your names for speakers, by the name Music Assistant shows (at most 50,
  each name 1 to 64 characters after trimming);
- the name of the speaker on the player's output (1 to 64 characters, or
  none);
- Music Assistant's address (an `http` or `https` URL with a host and no
  user name or password), or none, and its token as an encrypted secret
  (see the `secrets` capability).

#### Scenario: Settings survive a restart
- **WHEN** the grace period is changed to 5 minutes and Jukelight restarts
- **THEN** the grace period is 5 minutes after the restart

#### Scenario: Defaults on a fresh start
- **WHEN** Jukelight starts with an empty data folder and no settings in the environment
- **THEN** there is no player, the grace period is 10 minutes, the audio input limit is 90 minutes, and Music Assistant isn't connected

#### Scenario: Music Assistant connection survives a restart
- **WHEN** Music Assistant at http://192.168.1.50:8095 is connected and Jukelight restarts
- **THEN** Jukelight follows Music Assistant at http://192.168.1.50:8095 with the stored token after the restart

### Requirement: Invalid settings are refused
A change with an invalid value SHALL be refused as a whole, naming the
setting and the reason, and the stored settings SHALL stay as they were.

#### Scenario: Grace period out of range
- **WHEN** a change sets the grace period to 2000 minutes
- **THEN** it is refused with "grace period: expected whole minutes from 0 to 1440", and the stored grace period is unchanged

#### Scenario: Empty player address
- **WHEN** a change sets the player's address to "  "
- **THEN** it is refused with "player address: required", and nothing is stored

#### Scenario: Too long a speaker name
- **WHEN** a change names a speaker with 65 characters
- **THEN** it is refused, naming the speaker setting, and nothing is stored

### Requirement: Import from the environment once
When Jukelight starts and its data folder holds no settings yet, it SHALL
import `BLUOS_HOST`, `BLUOS_PORT`, `DISPLAY_GRACE_MINUTES`,
`INPUT_DISPLAY_MINUTES`, `SPEAKER_NAMES`, `PLAYER_OUTPUT_NAME`, `MA_URL`
and `MA_TOKEN` from the environment, then store them, the token
encrypted. When the data folder holds settings stored by a version without
a stored Music Assistant connection, Jukelight SHALL import only `MA_URL`
and `MA_TOKEN`, once. Jukelight SHALL import `MA_URL` and `MA_TOKEN`
only together: when one of them is missing or invalid, it imports neither
and logs a warning that names both. After the import Jukelight SHALL ignore all these
variables and log once per start, by variable name only, that each one
still set is ignored. An invalid value in the environment SHALL be skipped
with a warning naming the variable, and its default stored instead.

#### Scenario: An existing install upgrades
- **WHEN** Jukelight starts with an empty data folder, `BLUOS_HOST=192.168.1.40` and `DISPLAY_GRACE_MINUTES=5`
- **THEN** the stored player is 192.168.1.40 on port 11000, the grace period is 5 minutes, and the kiosk follows that player without any setup

#### Scenario: The environment changes after the import
- **WHEN** settings are stored, and Jukelight restarts with `BLUOS_HOST=192.168.1.41`
- **THEN** the stored player stays in use and the log says "BLUOS_HOST is set but ignored; change the player in the admin app"

#### Scenario: Invalid value at import
- **WHEN** Jukelight starts with an empty data folder and `DISPLAY_GRACE_MINUTES=abc`
- **THEN** the grace period stored is 10 minutes and a warning names `DISPLAY_GRACE_MINUTES`

#### Scenario: An install with stored settings upgrades
- **WHEN** settings were stored by the previous version, and this version starts with `MA_URL=http://192.168.1.50:8095` and `MA_TOKEN=example-token`
- **THEN** the stored settings stay as they were, Music Assistant at http://192.168.1.50:8095 is stored with the token encrypted, and Jukelight follows it without any setup

#### Scenario: Music Assistant in the environment after the import
- **WHEN** the Music Assistant connection was imported, and Jukelight restarts with `MA_URL=http://192.168.1.51:8095`
- **THEN** the stored connection stays in use and the log says "MA_URL is set but ignored; change Music Assistant in the admin app"

#### Scenario: Only half of the Music Assistant settings
- **WHEN** Jukelight imports with `MA_URL=http://192.168.1.50:8095` and no `MA_TOKEN`
- **THEN** Music Assistant isn't connected, the rest of the import is stored, and a warning names `MA_URL` and `MA_TOKEN`

### Requirement: Settings that stay in the environment
`HTTP_PORT`, `LOG_LEVEL`, `DATA_DIR` (default `/data`),
`BRAND_ASSETS_DIR`, `JUKELIGHT_DEVICE` and `JUKELIGHT_SECRET_KEY` SHALL
stay environment variables, read at start. `JUKELIGHT_DEVICE` (a fake
player) SHALL take the place of the stored player while it is set,
without changing it.

#### Scenario: Fake player
- **WHEN** a player is stored and Jukelight starts with `JUKELIGHT_DEVICE=fake:playing-with-queue`
- **THEN** the kiosk shows the fake player, and the stored player is unchanged

#### Scenario: Unusable data folder
- **WHEN** `DATA_DIR` names a folder Jukelight cannot write to
- **THEN** Jukelight stops at start with a message naming `DATA_DIR` and the folder

### Requirement: Changes apply without a restart
A stored change SHALL apply within 2 seconds, without a restart: a new
player address makes Jukelight follow that player, a new grace period or
input limit applies to the display decision, new speaker names apply to
the next snapshot, and a new or removed Music Assistant connection makes
Jukelight follow the new connection or stop following Music Assistant.

#### Scenario: New speaker name
- **WHEN** Music Assistant plays to "Example Portable Speaker" and the name "Kitchen" is stored for it
- **THEN** within 2 seconds the published snapshot names that speaker "Kitchen"

#### Scenario: New player address
- **WHEN** Jukelight follows the player at 192.168.1.40 and the address 192.168.1.41 is stored
- **THEN** within 2 seconds Jukelight stops following 192.168.1.40 and follows 192.168.1.41

#### Scenario: New Music Assistant connection
- **WHEN** Jukelight follows Music Assistant at http://192.168.1.50:8095 and http://192.168.1.51:8095 is connected
- **THEN** within 2 seconds Jukelight sends no more requests to 192.168.1.50 and follows Music Assistant at 192.168.1.51

#### Scenario: Music Assistant disconnected
- **WHEN** Jukelight follows Music Assistant and the admin disconnects it
- **THEN** within 2 seconds Jukelight sends no more requests to Music Assistant, and the published snapshot no longer holds content from Music Assistant
