## ADDED Requirements

### Requirement: Switching to another player
When the player changes while Jukelight runs, the monitor SHALL stop
following the old player and follow the new one, without ending the live
update streams. Until the new player's first report, the snapshot SHALL
show the new player as offline, never the old player's content.

#### Scenario: Live stream across the switch
- **WHEN** a kiosk follows the live updates and the player changes from "Example Player" to "Example Kitchen Player"
- **THEN** the same live stream delivers a snapshot of the new player, without reconnecting

#### Scenario: Old content never shows
- **WHEN** the old player was playing a track and the new player has not reported yet
- **THEN** the snapshot shows the player offline, without the old track

#### Scenario: Old player keeps reporting
- **WHEN** the old player sends a report after the switch
- **THEN** the snapshot ignores it

### Requirement: Running without a player
When no player is set, the monitor SHALL run and report the player as
offline with no name, until a player is set.

#### Scenario: No player yet
- **WHEN** Jukelight starts with no player set
- **THEN** the snapshot reports the player offline, with an empty name

#### Scenario: Player set later
- **WHEN** a player is set while Jukelight runs with none
- **THEN** the monitor follows it, without a restart
