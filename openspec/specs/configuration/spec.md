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
  none).

#### Scenario: Settings survive a restart
- **WHEN** the grace period is changed to 5 minutes and Jukelight restarts
- **THEN** the grace period is 5 minutes after the restart

#### Scenario: Defaults on a fresh start
- **WHEN** Jukelight starts with an empty data folder and no settings in the environment
- **THEN** there is no player, the grace period is 10 minutes and the audio input limit is 90 minutes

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
`INPUT_DISPLAY_MINUTES`, `SPEAKER_NAMES` and `PLAYER_OUTPUT_NAME` from the
environment, then store them. After that it SHALL ignore those variables
and log once per start, by variable name only, that each one still set is
ignored. An invalid value in the environment SHALL be skipped with a
warning naming the variable, and its default stored instead.

#### Scenario: An existing install upgrades
- **WHEN** Jukelight starts with an empty data folder, `BLUOS_HOST=192.168.1.40` and `DISPLAY_GRACE_MINUTES=5`
- **THEN** the stored player is 192.168.1.40 on port 11000, the grace period is 5 minutes, and the kiosk follows that player without any setup

#### Scenario: The environment changes after the import
- **WHEN** settings are stored, and Jukelight restarts with `BLUOS_HOST=192.168.1.41`
- **THEN** the stored player stays in use and the log says "BLUOS_HOST is set but ignored; change the player in the admin app"

#### Scenario: Invalid value at import
- **WHEN** Jukelight starts with an empty data folder and `DISPLAY_GRACE_MINUTES=abc`
- **THEN** the grace period stored is 10 minutes and a warning names `DISPLAY_GRACE_MINUTES`

### Requirement: Settings that stay in the environment
`HTTP_PORT`, `LOG_LEVEL`, `DATA_DIR` (default `/data`),
`BRAND_ASSETS_DIR`, `JUKELIGHT_DEVICE`, `MA_URL` and `MA_TOKEN` SHALL stay
environment variables, read at start as before. `JUKELIGHT_DEVICE`
(a fake player) SHALL take the place of the stored player while it is set,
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
input limit applies to the display decision, and new speaker names apply
to the next snapshot.

#### Scenario: New speaker name
- **WHEN** Music Assistant plays to "Example Portable Speaker" and the name "Kitchen" is stored for it
- **THEN** within 2 seconds the published snapshot names that speaker "Kitchen"

#### Scenario: New player address
- **WHEN** Jukelight follows the player at 192.168.1.40 and the address 192.168.1.41 is stored
- **THEN** within 2 seconds Jukelight stops following 192.168.1.40 and follows 192.168.1.41
