# administration Specification

## Purpose

Setting Jukelight up and changing its settings in a browser: the setup
state, the one admin account and how it is created, login and sessions,
the admin API, and the admin app's wizard and settings page.

## Requirements

### Requirement: Setup state
Jukelight SHALL report one of three setup states: "needs admin" (no
admin account), "needs player" (an admin, no player), or "ready". A
fake player set with `JUKELIGHT_DEVICE` SHALL count as a player.

#### Scenario: Fresh install
- **WHEN** Jukelight starts with an empty data folder and no player in the environment
- **THEN** the setup state is "needs admin"

#### Scenario: Upgraded install
- **WHEN** a player was imported from the environment and no admin exists
- **THEN** the setup state is "needs admin", and the kiosk follows the player as before

#### Scenario: Ready
- **WHEN** an admin exists and a player is stored
- **THEN** the setup state is "ready"

### Requirement: Setup code
While no admin exists, Jukelight SHALL hold a setup code of 8 characters
from an alphabet without look-alike characters (no 0, O, 1, I or L),
created anew at every start. It SHALL give the code only to requests from
the same machine (a loopback address) that carry no forwarding header
(`Forwarded`, `X-Forwarded-For`) and are addressed to a loopback name
(`localhost`, `127.0.0.1` or `[::1]`, with any port), never log it, and
drop it once the admin exists.

#### Scenario: The kiosk's own browser
- **WHEN** a request from 127.0.0.1 without forwarding headers asks for the setup state while no admin exists
- **THEN** the answer includes the setup code

#### Scenario: Another machine
- **WHEN** a request from 192.168.1.20 asks for the setup state
- **THEN** the answer has no setup code

#### Scenario: Through a proxy on the same machine
- **WHEN** a request from 127.0.0.1 with `X-Forwarded-For: 192.168.1.20` asks for the setup state
- **THEN** the answer has no setup code

#### Scenario: Addressed to another name
- **WHEN** a request from 127.0.0.1 without forwarding headers, addressed to `attacker.example:8080`, asks for the setup state
- **THEN** the answer has no setup code

#### Scenario: Restart
- **WHEN** Jukelight restarts while no admin exists
- **THEN** the setup code differs from the one before the restart

### Requirement: Create the admin
While no admin exists, Jukelight SHALL create the admin from a username
(1 to 32 characters after trimming) and a password (at least 10
characters), when either the setup code matches, or the setup window is
open. The setup window SHALL be open during the first 15 minutes after a
start, and only while no request from the same machine has received the
setup code since that start. Once an admin exists, creating another SHALL
be refused. The admin and the session of its first login SHALL be stored
together or not at all, and a request from the same machine that asks for
the code while an admin is being created SHALL be answered after it. The
password SHALL be stored only as a salted, slow hash, never in plain text,
and never logged.

#### Scenario: With the code
- **WHEN** no admin exists and a request sends the username "admin", a 12-character password and the current setup code
- **THEN** the admin is created and the request is logged in

#### Scenario: Wrong code
- **WHEN** a request sends a wrong setup code and a kiosk on the same machine has received the code
- **THEN** the admin is not created and the answer says the code is wrong

#### Scenario: No kiosk on this machine
- **WHEN** no request from the same machine has received the code, 5 minutes after the start, and a request sends a username and password without a code
- **THEN** the admin is created

#### Scenario: Window closed
- **WHEN** no request from the same machine has received the code, 16 minutes after the start, and a request sends a username and password without a code
- **THEN** the admin is not created and the answer says to restart Jukelight to open setup again

#### Scenario: Admin already exists
- **WHEN** an admin exists and a request asks to create one, with or without a code
- **THEN** it is refused and the existing admin is unchanged

#### Scenario: Short password
- **WHEN** a request sends a 9-character password with the right code
- **THEN** the admin is not created and the answer names the password's minimum length

#### Scenario: Password at rest
- **WHEN** the admin is created with the password "example-password"
- **THEN** the data folder contains no file with "example-password" in it

### Requirement: Login and sessions
The admin SHALL log in with the username and password, and receive a
session that lasts 30 days, held in a cookie that scripts can't read and
that other sites can't send. Each session SHALL belong to the admin that
started it and never work for another. Logging out SHALL end the session.
After 5 failed logins in a row from one address, Jukelight SHALL refuse
logins from that address for 1 minute, counting attempts still being
checked. Sessions SHALL survive a restart.

#### Scenario: Log in
- **WHEN** the admin logs in with the right username and password
- **THEN** the answer sets a session cookie marked `HttpOnly` and `SameSite=Strict`, and admin requests with it succeed

#### Scenario: Wrong password
- **WHEN** a login sends a wrong password
- **THEN** it is refused with the same message as for an unknown username

#### Scenario: Too many failures
- **WHEN** an address sends 5 wrong passwords in a row, then the right one within a minute
- **THEN** the sixth login is refused with "too many attempts; try again in a minute"

#### Scenario: Attempts sent at once
- **WHEN** an address sends 6 logins at once, 5 of them with wrong passwords
- **THEN** at most 5 of them are checked, and the others are refused with "too many attempts; try again in a minute"

#### Scenario: Log out
- **WHEN** the admin logs out
- **THEN** admin requests with the old session cookie are refused

#### Scenario: Session expires
- **WHEN** a session is 30 days and 1 minute old
- **THEN** admin requests with it are refused

### Requirement: Remove the admin
A command run inside the container (`jukelight reset-admin`) SHALL remove
the admin account and end all sessions, so setup opens again as at a
fresh start, with a new setup code and a new setup window, whether or not
the server has answered a setup request since it started. The stored
settings SHALL stay.

#### Scenario: Forgotten password
- **WHEN** `jukelight reset-admin` runs while an admin exists and a player is stored
- **THEN** the setup state becomes "needs admin", old sessions are refused, a new setup code exists, and the player stays stored

#### Scenario: A login during the removal
- **WHEN** a login has checked the old admin's password, then `jukelight reset-admin` runs and a new admin is created before the login stores its session
- **THEN** the login is refused, and no session of the old admin works for the new one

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

### Requirement: Admin app text
The admin app SHALL be in English, with all its text in one message file,
so that a translation needs no change to its components.

#### Scenario: No text in components
- **WHEN** the admin app's tests run
- **THEN** a test fails if a component renders text that isn't in the message file
