## MODIFIED Requirements

### Requirement: Secrets never leave Jukelight
No API response, log line, error message or URL SHALL contain a stored
secret, with one exception: the plug settings endpoint SHALL give the plug
password to the display agent, and only with the agent token, to a request
from the machine Jukelight runs on (see the `plug` capability). When a secret is stored, changed or removed, Jukelight SHALL log
that it changed, by the secret's name only.

#### Scenario: Reading the connection
- **WHEN** the Music Assistant token is stored and the admin reads the connection
- **THEN** the answer says a token is set and doesn't contain the token

#### Scenario: Changed token is logged
- **WHEN** the admin stores a new Music Assistant token
- **THEN** the log says the Music Assistant token changed and doesn't contain the token

#### Scenario: The admin reads the plug settings
- **WHEN** the plug password is stored and the admin reads the plug settings
- **THEN** the answer says a password is set and doesn't contain the password

#### Scenario: The agent gets the plug password
- **WHEN** the display agent asks for its plug settings with the agent token, from the machine Jukelight runs on
- **THEN** the answer holds the plug password, and no log line does
