## Purpose

The smart plug that switches the monitor's power: its settings, testing a
plug before they are stored, and the endpoint from which the display agent
on the host gets them. Jukelight never switches the plug itself.

## ADDED Requirements

### Requirement: Testing a plug
Given a plug's address, Jukelight SHALL send `GET http://<address>/shelly`
(an IPv6 address in brackets), which a Shelly answers without a password, waiting at most 5 seconds and
following no redirects. The result SHALL be one of: a Shelly of generation
2 or later (with its generation, its model, and whether its authentication
is on), a Shelly of generation 1 (not supported), not a Shelly, or no
answer.

#### Scenario: A Shelly Gen 3 with authentication
- **WHEN** the address answers `/shelly` with `"gen": 3`, the model "S3PL-30110EU" and `"auth_en": true`
- **THEN** the result is a Shelly of generation 3, model "S3PL-30110EU", with its authentication on

#### Scenario: A Shelly Gen 1
- **WHEN** the address answers `/shelly` without `gen`, as generation 1 does
- **THEN** the result is a Shelly of generation 1, which isn't supported

#### Scenario: Something else answers
- **WHEN** a web server that isn't a Shelly answers at the address
- **THEN** the result is "not a Shelly"

#### Scenario: Nothing answers
- **WHEN** nothing answers at 192.168.1.99 within 5 seconds
- **THEN** the result is "no answer"

### Requirement: The agent token
Jukelight SHALL create an agent token on the admin's request: 32 random
bytes, written as 64 hexadecimal characters. It SHALL store only the
token's SHA-256 hash and when it was created, and at most one token:
creating one SHALL replace any earlier token. It SHALL log that the agent
token changed, never the token.

#### Scenario: A new token replaces the old
- **WHEN** an agent token exists and the admin creates another
- **THEN** only the new token works, and the database holds only its hash

### Requirement: Plug settings for the display agent
`GET /api/v1/agent/plug` SHALL answer only a request with the agent token
as a bearer `Authorization` header, from the machine Jukelight runs on
(the same check as for the setup code: a loopback peer, no `Forwarded` or
`X-Forwarded-For` header, and a loopback name in `Host`). It SHALL answer
401 without a valid token and 403 from anywhere else, in both cases
without any setting. The answer SHALL be plain text, one setting per line,
so a shell script can read it: `kind shelly`, `address <address>` and
`password-base64 <the password in base64>` (the last line only when a
password is stored); or the single line `none` without a plug. It SHALL
never be cached.

#### Scenario: The agent asks
- **WHEN** a Shelly plug at 192.168.1.60 is stored with a password, and a request from the machine itself sends the agent token
- **THEN** the answer is `kind shelly`, `address 192.168.1.60` and `password-base64` with the password in base64

#### Scenario: No plug
- **WHEN** no plug is stored and the agent asks with its token
- **THEN** the answer is `none`

#### Scenario: Wrong or missing token
- **WHEN** a request from the machine itself sends no token, or an old one
- **THEN** the answer is 401 and holds no setting

#### Scenario: Another machine
- **WHEN** a request from 192.168.1.20 sends the agent token
- **THEN** the answer is 403 and holds no setting
