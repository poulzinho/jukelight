# secrets Specification

## Purpose

How Jukelight keeps the secrets it sends to other services, such as the
Music Assistant token: encrypted at rest with a key kept outside the
database, readable only by Jukelight, and never shown again once stored.

## Requirements

### Requirement: Secrets encrypted at rest
Jukelight SHALL store each secret it sends to another service encrypted
with AES-256-GCM, with a fresh random nonce for every stored value, the
version of the key that encrypted it, and the secret's name bound to the
value as associated data. The data folder's database SHALL NOT hold any
secret in plain text, and a value stored under one name SHALL NOT be
readable under another.

#### Scenario: The database alone reveals nothing
- **WHEN** the Music Assistant token "example-token-1234567890" is stored
- **THEN** no file in the data folder contains that token in plain text

#### Scenario: The same token stored twice
- **WHEN** the same token is stored twice
- **THEN** the two stored values differ

#### Scenario: A value moved to another name
- **WHEN** the stored value of one secret is copied into the row of another secret
- **THEN** reading the other secret fails as unreadable instead of returning the first secret

### Requirement: The secret key
Jukelight SHALL take the secret key from `JUKELIGHT_SECRET_KEY` (32 bytes
in base64) when it is set. Otherwise it SHALL use the file `secret.key`
in the data folder, creating it with a new random key on the first start,
readable and writable only by its owner. When `JUKELIGHT_SECRET_KEY` is
set but isn't 32 bytes in base64, or the key file exists but can't be read
or doesn't hold a key, Jukelight SHALL stop at start with a message that
names the variable or the file, and never the key.

#### Scenario: First start without a key
- **WHEN** Jukelight starts with an empty data folder and no `JUKELIGHT_SECRET_KEY`
- **THEN** the data folder holds a new `secret.key` that only its owner can read and write

#### Scenario: Key from the environment
- **WHEN** Jukelight starts with a valid `JUKELIGHT_SECRET_KEY`
- **THEN** it uses that key and creates no `secret.key`

#### Scenario: Unusable key in the environment
- **WHEN** Jukelight starts with `JUKELIGHT_SECRET_KEY=not-a-key`
- **THEN** it stops at start with a message naming `JUKELIGHT_SECRET_KEY` that doesn't contain "not-a-key"

#### Scenario: Damaged key file
- **WHEN** the data folder's `secret.key` holds 5 bytes
- **THEN** Jukelight stops at start with a message naming `secret.key`

### Requirement: A secret that can't be read
When a stored secret can't be decrypted (for example after the key
changed, or the stored value is damaged), Jukelight SHALL keep running,
treat that secret as not set, and log a warning that names the secret and
not its value. The admin SHALL be able to see that the secret can't be
read, and store it again.

#### Scenario: Another key
- **WHEN** a Music Assistant token was stored with one key and Jukelight starts with another
- **THEN** Jukelight starts, doesn't follow Music Assistant, logs that the Music Assistant token can't be read, and the admin API reports the token as unreadable

#### Scenario: Stored again
- **WHEN** the token is unreadable and the admin connects Music Assistant again
- **THEN** the new token is stored with the current key and Jukelight follows Music Assistant

### Requirement: Secrets never leave Jukelight
No API response, log line, error message or URL SHALL contain a stored
secret. When a secret is stored, changed or removed, Jukelight SHALL log
that it changed, by the secret's name only.

#### Scenario: Reading the connection
- **WHEN** the Music Assistant token is stored and the admin reads the connection
- **THEN** the answer says a token is set and doesn't contain the token

#### Scenario: Changed token is logged
- **WHEN** the admin stores a new Music Assistant token
- **THEN** the log says the Music Assistant token changed and doesn't contain the token
