## ADDED Requirements

### Requirement: Set me up screen
While the setup state is "needs admin" and no player is set, or "needs
player", the kiosk SHALL show a "Set me up" screen instead of the idle
screen: the admin app's addresses, the step that remains ("Create the
admin" or "Choose your player"), and the setup code when the backend
gives it. Whether a player is set comes from the setup state, not from
the snapshot, which can't tell a missing player from one that hasn't
reported yet. When the state becomes "ready", or a player is set, it SHALL
show the usual screens, within 5 seconds and without a reload.

#### Scenario: Fresh install on the kiosk's own browser
- **WHEN** the setup state is "needs admin", no player is set, and the answer has the code "ABCD2345"
- **THEN** the screen shows "Set me up", the addresses, "Create the admin" and the code "ABCD2345" in large type

#### Scenario: Another machine's browser
- **WHEN** the answer has no code
- **THEN** the screen shows the addresses and the step, and no code

#### Scenario: Waiting for the player
- **WHEN** the setup state is "needs player"
- **THEN** the screen shows the addresses and "Choose your player", without a code

#### Scenario: Setup finished
- **WHEN** the player is saved in the admin app
- **THEN** within 5 seconds the kiosk shows the idle or playing screen

#### Scenario: Upgraded install, playing
- **WHEN** the setup state is "needs admin", a player is set and it plays
- **THEN** the kiosk shows the usual playing screen, with no setup text

#### Scenario: Upgraded install, idle
- **WHEN** the setup state is "needs admin", a player is set and nothing plays
- **THEN** the idle screen shows, under "nothing playing", one line "Finish setup at" with the first address and, when the backend gives it, the code

#### Scenario: Landscape and portrait
- **WHEN** the "Set me up" screen shows in landscape and in portrait
- **THEN** nothing runs past the screen and the code is readable from across the room
