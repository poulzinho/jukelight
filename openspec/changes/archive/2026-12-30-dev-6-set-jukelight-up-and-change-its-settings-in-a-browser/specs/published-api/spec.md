## ADDED Requirements

### Requirement: Setup state for the kiosk
`GET /api/v1/setup` SHALL report the setup state ("needs-admin",
"needs-player" or "ready"), whether a player is set (a fake player
counts), the admin app's addresses, and, only under the conditions of the
setup code, the setup code. The addresses SHALL be
`http://<host name>.local:<port>/admin` and one address per private IPv4
address of the machine. It SHALL require no login.

#### Scenario: Fresh install, the kiosk's own browser
- **WHEN** the kiosk on the same machine asks while no admin exists, the machine is named "jukelight" with the address 192.168.1.10, on port 8080
- **THEN** the answer is `{"state": "needs-admin", "player": false, "addresses": ["http://jukelight.local:8080/admin", "http://192.168.1.10:8080/admin"], "code": "ABCD2345"}` (with the current code)

#### Scenario: Upgraded install, player not reported yet
- **WHEN** no admin exists and a player was imported, which hasn't reported yet
- **THEN** the answer has `"state": "needs-admin"` and `"player": true`

#### Scenario: Ready
- **WHEN** the setup state is "ready"
- **THEN** the answer is `{"state": "ready", "player": true, "addresses": [...]}`, without a code

### Requirement: Admin app files
The backend SHALL serve the admin app at `/admin` from files built into
the binary, and any path under `/admin/` that isn't a file SHALL return
the admin app's page, so its own links work when reloaded.

#### Scenario: Open the admin app
- **WHEN** a browser requests `/admin`
- **THEN** the response is the admin app's HTML page

#### Scenario: Reload a page of the app
- **WHEN** a browser requests `/admin/settings`
- **THEN** the response is the admin app's HTML page
