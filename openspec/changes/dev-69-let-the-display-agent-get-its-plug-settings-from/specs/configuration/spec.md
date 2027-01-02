## MODIFIED Requirements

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
  (see the `secrets` capability);
- the smart plug: its type (Shelly Gen 2 or later, the only one so far) and
  address (a host name or IP address, as for the player, without a port),
  or none, and its password as an encrypted secret.

#### Scenario: Settings survive a restart
- **WHEN** the grace period is changed to 5 minutes and Jukelight restarts
- **THEN** the grace period is 5 minutes after the restart

#### Scenario: Defaults on a fresh start
- **WHEN** Jukelight starts with an empty data folder and no settings in the environment
- **THEN** there is no player, the grace period is 10 minutes, the audio input limit is 90 minutes, and Music Assistant isn't connected

#### Scenario: Music Assistant connection survives a restart
- **WHEN** Music Assistant at http://192.168.1.50:8095 is connected and Jukelight restarts
- **THEN** Jukelight follows Music Assistant at http://192.168.1.50:8095 with the stored token after the restart

#### Scenario: Plug settings survive a restart
- **WHEN** a Shelly plug at 192.168.1.60 is stored with a password, and Jukelight restarts
- **THEN** the plug's type and address are the same after the restart, and the password is still set
