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
and store nothing unless it works.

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

### Requirement: First wizard
The admin app SHALL lead through setup in order: while the state is "needs
admin", create the admin (with a field for the setup code, which the
kiosk shows); then, while the state is "needs player", choose the player.
The player step SHALL list the players found on the network, offer typing
an address instead, and test the chosen player before saving it. After
the player is saved, the wizard SHALL offer connecting Music Assistant as
an optional step that can be skipped. When the state is "ready" and the
wizard isn't in that step, the app SHALL open the settings page.

#### Scenario: Fresh install
- **WHEN** the admin app opens and the state is "needs admin"
- **THEN** it shows the form to create the admin, with the setup code field

#### Scenario: Players found
- **WHEN** the player step opens and the network has players named "Example Player" and "Example Kitchen Player"
- **THEN** both are listed with their addresses, and choosing one tests it

#### Scenario: No player found
- **WHEN** the player step opens and no player is found within 5 seconds
- **THEN** it says so and offers typing an address

#### Scenario: Test fails
- **WHEN** the address typed is 192.168.1.99 and nothing answers there
- **THEN** the wizard says "No player answers at 192.168.1.99" and doesn't save it

#### Scenario: Music Assistant step
- **WHEN** the player is saved
- **THEN** the wizard offers connecting Music Assistant, listing the servers found, with a button to skip

#### Scenario: Music Assistant skipped
- **WHEN** the admin skips the Music Assistant step
- **THEN** nothing about Music Assistant is stored, and the wizard says Jukelight is set up and opens the settings page

#### Scenario: Done
- **WHEN** the admin connects Music Assistant in the wizard, or skips it
- **THEN** the wizard says Jukelight is set up and opens the settings page

### Requirement: Settings page
The admin app SHALL show the stored settings, change them, and show each
refused value next to its field with the reason. Changing the player
SHALL offer the same list, address field and test as the wizard. A Music
Assistant section SHALL show the connected address and whether a token is
set, and SHALL offer connecting (found servers or a typed address, then a
username and password or a token), connecting again, and disconnecting.
It SHALL never show a token, and SHALL empty the password field once
connecting is done, whether it worked or not.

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
