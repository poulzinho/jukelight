## ADDED Requirements

### Requirement: Finding players
Jukelight SHALL find BluOS players on the local network by their mDNS
announcement (`_musc._tcp`), and report each one's name, address and
port, for 5 seconds per search. A player announced on several addresses
SHALL be reported once, with its IPv4 address.

#### Scenario: Two players announce themselves
- **WHEN** the network has announcements from "Example Player" at 192.168.1.40 and "Example Kitchen Player" at 192.168.1.41, both on port 11000
- **THEN** the search reports both, with their names, addresses and port 11000

#### Scenario: Nothing announced
- **WHEN** no player announces itself within 5 seconds
- **THEN** the search reports an empty list

#### Scenario: Other services
- **WHEN** the network also announces a printer and a Music Assistant server
- **THEN** neither is reported

### Requirement: Testing an address
Jukelight SHALL test a player's address by asking `/SyncStatus`, within 5
seconds, and report the player's name and model, or why the test failed:
nothing answers, or the answer is not a BluOS player's.

#### Scenario: A player answers
- **WHEN** 192.168.1.40 answers `/SyncStatus` with `name="Example Player"` and `modelName="Example Model"`
- **THEN** the test reports "Example Player", model "Example Model"

#### Scenario: Nothing answers
- **WHEN** nothing answers at 192.168.1.99 within 5 seconds
- **THEN** the test reports that nothing answers there

#### Scenario: Something else answers
- **WHEN** 192.168.1.30 answers with a web page that isn't `/SyncStatus`
- **THEN** the test reports that the answer isn't from a BluOS player
