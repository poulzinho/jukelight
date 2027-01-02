## MODIFIED Requirements

### Requirement: Admin API
The admin API under `/api/v1/admin/` SHALL answer only requests with a
valid session, except for creating the admin, logging in and logging out
(which clears the session cookie, valid or not). The admin API SHALL
refuse requests that change something unless they send JSON. It SHALL
let the admin read the settings, change them (as one change, all or
nothing), find players on the network, and test a player's address. For
Music Assistant it SHALL let the admin read the connection (the address,
and whether the token is set, not set or unreadable, never the token),
find servers on the network, connect (with a username and password, or
with a token), and disconnect. Connecting SHALL test the connection first
and store nothing unless it works. For the smart plug it SHALL let the
admin read the plug settings (the type, the address, and whether the
password is set, never the password), test a plug's address, store the
settings (the password only when one is sent), and remove them. For the
display agent it SHALL let the admin see whether an agent token exists and
when it was created, and create one, which replaces any earlier token; the
new token SHALL be in that answer only, and never again.

#### Scenario: Log out without a session
- **WHEN** a request without a valid session sends a JSON logout
- **THEN** the answer clears the session cookie and changes nothing else

#### Scenario: Without a session
- **WHEN** a request without a session asks for the settings
- **THEN** the answer is 401 and holds no setting

#### Scenario: Read the settings
- **WHEN** the admin asks for the settings
- **THEN** the answer holds the player's address and port, the grace period, the audio input limit, the speaker names and the output speaker's name

#### Scenario: Change the settings
- **WHEN** the admin sends a grace period of 5 minutes
- **THEN** it is stored and the answer holds the stored settings

#### Scenario: Not JSON
- **WHEN** a request with a valid session sends a change as a form
- **THEN** it is refused and nothing changes

#### Scenario: Read the Music Assistant connection
- **WHEN** Music Assistant at http://192.168.1.50:8095 is connected and the admin reads the connection
- **THEN** the answer holds the address and says the token is set, and doesn't contain the token

#### Scenario: Connect with a login
- **WHEN** the admin connects http://192.168.1.50:8095 with a username and password that Music Assistant accepts
- **THEN** the token Jukelight created is stored, the answer says the token is set, and Jukelight follows that Music Assistant

#### Scenario: Connect with a token
- **WHEN** the admin connects http://192.168.1.50:8095 with a token that Music Assistant accepts
- **THEN** the token is stored and the answer says the token is set

#### Scenario: Connecting fails
- **WHEN** the admin connects with a password Music Assistant refuses
- **THEN** the answer gives the reason "wrong credentials", and the stored connection is unchanged

#### Scenario: Disconnect
- **WHEN** the admin disconnects Music Assistant
- **THEN** the address and the token are removed and Jukelight stops following Music Assistant

#### Scenario: Store the plug
- **WHEN** the admin stores a Shelly plug at 192.168.1.60 with a password
- **THEN** the answer holds the type and address and says the password is set, without the password

#### Scenario: Change the plug's address only
- **WHEN** a plug with a password is stored and the admin sends only a new address, 192.168.1.61
- **THEN** the address is 192.168.1.61 and the stored password stays

#### Scenario: Create the agent token
- **WHEN** the admin creates an agent token
- **THEN** the answer holds the new token once, a later read says a token exists with its creation time and doesn't hold it, and an earlier token no longer works

### Requirement: Settings page
The admin app SHALL show the stored settings, change them, and show each
refused value next to its field with the reason. Changing the player
SHALL offer the same list, address field and test as the wizard. A Music
Assistant section SHALL show the connected address and whether a token is
set, and SHALL offer connecting (found servers or a typed address, then a
username and password or a token), connecting again, and disconnecting.
It SHALL never show a token, and SHALL empty the password field once
connecting is done, whether it worked or not. A smart plug section SHALL
show the plug's type and address and whether its password is set, and
SHALL offer changing them, testing the plug, and removing it; its password
field SHALL stay empty and leave the password unchanged unless the admin
types a new one. A display agent section SHALL say whether an agent token
exists, and SHALL offer creating one (or a new one, replacing the old):
the new token SHALL show once, with where to put it on the host, and be
gone from the page when the admin leaves the section or reloads.

#### Scenario: Change the grace period
- **WHEN** the admin sets the grace period to 5 and saves
- **THEN** the page shows the saved value, and the display decision uses 5 minutes

#### Scenario: Refused value
- **WHEN** the admin sets the grace period to 2000 and saves
- **THEN** the page shows "expected whole minutes from 0 to 1440" next to the grace period, and nothing is saved

#### Scenario: Not connected
- **WHEN** no Music Assistant connection is stored
- **THEN** the Music Assistant section says Music Assistant isn't connected and offers connecting it

#### Scenario: Connected
- **WHEN** Music Assistant at http://192.168.1.50:8095 is connected
- **THEN** the section shows http://192.168.1.50:8095 and "Token set", and offers connecting again and disconnecting

#### Scenario: Wrong password
- **WHEN** the admin connects with a password Music Assistant refuses
- **THEN** the section says "Music Assistant refused the username or password", the password field is empty, and the stored connection is unchanged

#### Scenario: Unreadable token
- **WHEN** the stored token can't be read
- **THEN** the section says the token can't be read and asks to connect again

#### Scenario: Test the plug
- **WHEN** the admin tests the address 192.168.1.60 and a Shelly Gen 3 with authentication on answers there
- **THEN** the section says a Shelly of generation 3 answers, with its authentication on

#### Scenario: Password left unchanged
- **WHEN** a plug with a password is stored and the admin changes only its address and saves
- **THEN** the password field is empty and the section still says the password is set

#### Scenario: The agent token shows once
- **WHEN** the admin creates an agent token
- **THEN** the section shows the token with where to put it, and after a reload it says a token exists without showing it
