## ADDED Requirements

### Requirement: New timings apply at once
A new grace period or audio input limit SHALL apply to the next display
decision, counting from when the player became inactive, not from the
change.

#### Scenario: Shorter grace period
- **WHEN** the player has been stopped for 6 minutes with a grace period of 10 minutes, and the grace period changes to 5 minutes
- **THEN** the decision becomes off at once

#### Scenario: Longer grace period
- **WHEN** the player has been stopped for 6 minutes with a grace period of 10 minutes, and the grace period changes to 20 minutes
- **THEN** the decision stays on and becomes off 14 minutes later

#### Scenario: Longer grace period while off
- **WHEN** the decision became off after a 10-minute grace period, and the grace period changes to 60 minutes
- **THEN** the decision stays off until the player plays

### Requirement: On until a player is set
While no player is set, the display decision SHALL stay on, so the "Set me
up" screen can be seen. Once a player is set, the grace period SHALL count
from that moment, as at a start.

#### Scenario: Waiting for setup
- **WHEN** no player is set for an hour
- **THEN** the decision stays on

#### Scenario: Player set
- **WHEN** a player is set, the grace period is 10 minutes and the player stays stopped
- **THEN** the decision becomes off 10 minutes after the player was set
