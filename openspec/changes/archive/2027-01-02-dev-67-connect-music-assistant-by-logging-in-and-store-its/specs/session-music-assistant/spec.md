## ADDED Requirements

### Requirement: Following the stored connection
The Music Assistant provider SHALL follow the stored Music Assistant
connection: its address and its token. Without a stored address, or
without a readable token, there SHALL be no provider and Jukelight SHALL
send no request to Music Assistant. When the stored connection changes,
the provider for the old connection SHALL stop and one for the new
connection SHALL start, without restarting Jukelight or the player's
stream.

#### Scenario: No connection
- **WHEN** no Music Assistant connection is stored
- **THEN** Jukelight sends no request to Music Assistant, and a stream from any host is not claimed by Music Assistant

#### Scenario: Connection replaced
- **WHEN** the provider follows http://192.168.1.50:8095 and the connection changes to http://192.168.1.51:8095 with another token
- **THEN** requests go only to 192.168.1.51 with the new token, and streams from 192.168.1.51 are claimed

#### Scenario: Token replaced
- **WHEN** the provider follows http://192.168.1.50:8095 and only the token changes
- **THEN** the next request sends the new token

### Requirement: Logging in to create a token
Given a Music Assistant address, a username and a password, Jukelight
SHALL log in with `POST /auth/login` (built-in login), then create a
long-lived token named "Jukelight" with the command `auth/token/create`,
using the session from the login. Jukelight SHALL keep only the
long-lived token. It SHALL NOT store or log the password or the login's
session token. Jukelight SHALL report a refused login as wrong
credentials, and a refused token creation as not allowed, without the
values sent.

#### Scenario: Login works
- **WHEN** Music Assistant at http://192.168.1.50:8095 accepts the username "jukelight" and its password
- **THEN** Jukelight gets a long-lived token named "Jukelight", and neither the password nor the session token is stored

#### Scenario: Wrong password
- **WHEN** Music Assistant refuses the login
- **THEN** the result is "wrong credentials", nothing is stored, and the log doesn't contain the password

#### Scenario: Token creation refused
- **WHEN** the login works but Music Assistant refuses to create a token
- **THEN** the result is "not allowed" and nothing is stored

### Requirement: Testing a connection
Before a connection is stored, Jukelight SHALL check it: the address
answers as a Music Assistant server, and a command that needs a token
(`providers`) succeeds with the token. The result SHALL be one of: works
(with the server's version), no answer, not Music Assistant, or token
refused.

#### Scenario: Works
- **WHEN** the address answers as Music Assistant 2.10.0 and accepts the token
- **THEN** the result is "works" with version 2.10.0

#### Scenario: Nothing answers
- **WHEN** nothing answers at http://192.168.1.99:8095 within 5 seconds
- **THEN** the result is "no answer"

#### Scenario: Something else answers
- **WHEN** a web server that isn't Music Assistant answers at the address
- **THEN** the result is "not Music Assistant"

#### Scenario: Token refused
- **WHEN** the address answers as Music Assistant and refuses the token with 401
- **THEN** the result is "token refused"

### Requirement: Finding Music Assistant servers
Jukelight SHALL find Music Assistant servers that announce themselves
over mDNS (`_mass._tcp`) within 5 seconds, and list each once with a name
and an address (`http://` with the announced host and port).

#### Scenario: One server found
- **WHEN** a Music Assistant server announces itself at 192.168.1.50 on port 8095
- **THEN** the list holds one server with the address http://192.168.1.50:8095

#### Scenario: Other services ignored
- **WHEN** the network has a BluOS player announcing `_musc._tcp` and no Music Assistant server
- **THEN** the list is empty

## MODIFIED Requirements

### Requirement: Token handling
The provider SHALL send the token only as a bearer `Authorization` header.
No token (long-lived or from a login) and no password SHALL appear in
logs, error messages, URLs or any API response.

#### Scenario: Failed request is logged
- **WHEN** a request to Music Assistant fails
- **THEN** the log message does not contain the token

#### Scenario: Failed login is logged
- **WHEN** a login to Music Assistant fails
- **THEN** the log message contains neither the password nor any token
