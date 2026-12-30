# published-api Specification

## Purpose

The versioned HTTP API the kiosk consumes: the current player snapshot as
JSON and live updates over Server-Sent Events, in Jukelight's own terms.

## Requirements

### Requirement: Current snapshot
`GET /api/v1/player` SHALL return the current snapshot as JSON, with:
`online`, `deviceName`, `state` (`playing`, `paused`, `stopped`,
`buffering`), `session` (`label`, `available`), `track` (`title`,
`artists`, `album`) or null, `artUrl` or null, `position` (`elapsed`,
`duration`, `observedAt` in epoch milliseconds) or null, `quality`
(`label`, `detail`, `hiRes`) or null, `queue` (a list of entries with
`title`, `artists`, `artUrl`) or null when not applicable, `palette`
(`background` and `accent`, each `[red, green, blue]` from 0 to 255) or
null, and `input` (`kind`: `optical`, `analog`, `hdmi-arc` or `other`;
`name`; `startedAt`, when its signal started, in epoch milliseconds, or
null while waiting for a signal) or null.

#### Scenario: Playing track
- **WHEN** the player plays "Example Song" and the kiosk requests `GET /api/v1/player`
- **THEN** the response is 200 JSON with `state` "playing" and `track.title` "Example Song"

#### Scenario: Nothing playing
- **WHEN** the player is stopped with no content and the kiosk requests `GET /api/v1/player`
- **THEN** the response has `state` "stopped" and `track` null

#### Scenario: Album colours
- **WHEN** the snapshot has the background colour (73, 51, 38) and the accent colour (209, 147, 108)
- **THEN** the response has `palette.background` [73, 51, 38] and `palette.accent` [209, 147, 108]

#### Scenario: No album colours
- **WHEN** the snapshot has no colours
- **THEN** the response has `palette` null

#### Scenario: Input plays
- **WHEN** the player plays its optical input named "Example Input", whose signal started at 1,000,000 ms
- **THEN** the response has `input.kind` "optical", `input.name` "Example Input", `input.startedAt` 1000000, `session.label` "Optical input", `track` null and `queue` null

#### Scenario: Input waiting for a signal
- **WHEN** the player's optical input waits for a signal
- **THEN** the response has `input.startedAt` null

#### Scenario: No input
- **WHEN** the player plays a streaming service
- **THEN** the response has `input` null

### Requirement: Live updates
`GET /api/v1/player/events` SHALL be a Server-Sent Events stream. It SHALL
send the current snapshot immediately after a client connects, then a new
snapshot whenever a change is detected, except progress that matches the
predicted elapsed time. It SHALL send a comment line at least every 30
seconds so clients can detect a dead connection.

#### Scenario: Connect
- **WHEN** a client opens `GET /api/v1/player/events`
- **THEN** the first event contains the current snapshot

#### Scenario: Track change
- **WHEN** a client is connected and the track changes
- **THEN** the client receives an event with the new snapshot

#### Scenario: Normal progress
- **WHEN** a client is connected and only the elapsed time advances as predicted
- **THEN** the client receives no snapshot event

#### Scenario: Heartbeat
- **WHEN** a client is connected and nothing changes for 30 seconds
- **THEN** the client has received at least one comment line

### Requirement: No vendor data in the API
API responses SHALL contain neither vendor field names nor the address of
the player or any other system.

#### Scenario: Response content
- **WHEN** the player is configured at 192.168.1.40 and the kiosk requests `GET /api/v1/player`
- **THEN** the response contains neither "192.168.1.40" nor any BluOS field name such as "title1" or "streamUrl"

### Requirement: Kiosk files
The backend SHALL serve the kiosk app at `/` from files built into the
binary, so the kiosk needs no other server.

#### Scenario: Open the kiosk
- **WHEN** a browser requests `/`
- **THEN** the response is the kiosk's HTML page

### Requirement: Live streams end on shutdown
When the backend is asked to stop (SIGTERM or Ctrl-C), it SHALL end every
open live update stream before shutting down, so a graceful shutdown does
not wait for kiosks that never disconnect. Clients then reconnect to the
next start.

#### Scenario: Shutdown with a kiosk connected
- **WHEN** a client has `GET /api/v1/player/events` open and shutdown is requested
- **THEN** the event stream ends within 1 second

#### Scenario: No shutdown requested
- **WHEN** a client has the event stream open and no shutdown is requested
- **THEN** the stream stays open and keeps sending comment lines

### Requirement: Display decisions
`GET /api/v1/display` SHALL be a Server-Sent Events stream of display
decisions. It SHALL send the current decision immediately after a client
connects, then every new decision, each as an event named `display` whose
data is `on` or `off`. It SHALL send a comment line at least every 30
seconds.

#### Scenario: Connect
- **WHEN** the decision is on and a client opens `GET /api/v1/display`
- **THEN** the first event is a `display` event with the data `on`

#### Scenario: Decision changes
- **WHEN** a client is connected and the decision changes to off
- **THEN** the client receives a `display` event with the data `off`

#### Scenario: Heartbeat
- **WHEN** a client is connected and the decision does not change for 30 seconds
- **THEN** the client has received at least one comment line

#### Scenario: Shutdown
- **WHEN** a client has the display stream open and shutdown is requested
- **THEN** the stream ends within 1 second

### Requirement: Kiosk build
The backend SHALL identify the kiosk build it serves by a short identifier
derived from the built kiosk page, which changes whenever any kiosk file
changes. The kiosk page it serves SHALL carry the identifier as
`<meta name="jukelight-build" content="…">`. On every connection,
`GET /api/v1/player/events` SHALL send the identifier as a `build` event
right after the first snapshot.

#### Scenario: Page carries the build
- **WHEN** a browser requests `/`
- **THEN** the page contains `<meta name="jukelight-build">` with the backend's build identifier

#### Scenario: Stream announces the build
- **WHEN** a client opens `GET /api/v1/player/events`
- **THEN** the first event is the current snapshot and the second a `build` event with the same identifier as the page

### Requirement: Cover and backdrop URLs
In the snapshot, `artUrl` SHALL point to the large version of the track's
cover, and `backdropUrl` to its backdrop version; both SHALL be `null`
without a cover. The artwork of "Up next" entries SHALL keep pointing to
the original version.

#### Scenario: Track with a cover
- **WHEN** the current track has a cover
- **THEN** the snapshot has an `artUrl` for the large version and a `backdropUrl` for the backdrop version of the same cover

#### Scenario: Track without a cover
- **WHEN** the current track has no cover
- **THEN** `artUrl` and `backdropUrl` are `null`

### Requirement: Source and device
The snapshot SHALL contain `source` with `brand` (a short identifier such
as `qobuz`, or `null`), `name`, and `via` (the route: `name` and
`available`, or `null`), and `device` with `brand` (or `null`) and `name`
(the player's name). The existing `session` label SHALL stay.

#### Scenario: Qobuz through Music Assistant
- **WHEN** the snapshot's source is Qobuz through Music Assistant on a Bluesound player named "Example Player"
- **THEN** `source` is `{"brand": "qobuz", "name": "Qobuz", "via": {"name": "Music Assistant", "available": true, …}}` and `device` is `{"brand": "bluesound", "name": "Example Player", …}`

### Requirement: Brand logos
The backend SHALL serve logos that the user puts into the brand assets
folder (`brand-assets/`, configurable), named `<brand>.svg` or
`<brand>.png`, at `/api/v1/logos/{brand}`, and SHALL notice added or
removed files without a restart. A brand's `logoUrl` (in `source`, in
`source.via`, in `device`, and for Hi-Res in `quality.hiResLogoUrl`, under
the brand `hi-res`) SHALL be present only when its logo exists, and
`null` otherwise. The repository SHALL contain no brand logos.

#### Scenario: Logo supplied
- **WHEN** the folder contains `qobuz.svg` and the source's brand is qobuz
- **THEN** `source.logoUrl` points to `/api/v1/logos/qobuz`, which serves the SVG

#### Scenario: No logo
- **WHEN** the folder contains no logo for the source's brand
- **THEN** `source.logoUrl` is `null`

#### Scenario: Logo added later
- **WHEN** the backend runs and `spotify.png` is added to the folder
- **THEN** the next snapshot with the brand spotify has a `logoUrl`, without a restart

#### Scenario: Unknown brand requested
- **WHEN** a client requests `/api/v1/logos/example` and no such logo exists
- **THEN** the response is 404

### Requirement: Quality details
Next to its existing `label`, `detail` and `hiRes`, the snapshot's
`quality` SHALL contain `codec` (in capitals, such as "FLAC"), `bitDepth`
and `sampleRateHz` for a lossless format, or `bitrate` (bits per second) for a lossy one; the
fields that don't apply SHALL be `null`.

#### Scenario: Lossless
- **WHEN** the quality is FLAC at 24 bits and 96 000 Hz
- **THEN** `quality` has `codec` "FLAC", `bitDepth` 24, `sampleRateHz` 96000 and `bitrate` `null`

#### Scenario: Lossy
- **WHEN** the quality is 160 kbps
- **THEN** `quality` has `bitrate` 160000 and `codec`, `bitDepth` and `sampleRateHz` `null`

### Requirement: Signal
The snapshot SHALL contain a `signal` describing how the music reaches the
player, or `null` when nothing plays from a session (idle, or an input):
- `class`: the quality class of the whole path, the lowest of the source's
  and the delivered quality: `"hi-res"` (the Hi-Res rule), `"lossless"`
  (any other lossless format), `"lossy"`, or `"unknown"` when the source's
  quality is not reported;
- `source`: the quality as the source delivers it (the same fields as
  `quality`), or `null`;
- `delivered`: the quality the route sends to the player, or `null` when
  there is no route or it is not reported;
- `changes`: what the route changed, each an object with a `kind` of
  `"resampled"`, `"bitDepth"`, `"normalised"` (with `gainDb`, or `null`)
  or `"dsp"`, in that order;
- `hiResLogoUrl`: the Hi-Res logo's URL when `class` is `"hi-res"` and the
  logo is supplied, otherwise `null`.

#### Scenario: Hi-Res through Music Assistant
- **WHEN** Qobuz delivers FLAC 24/96 and Music Assistant sends FLAC 24/96, normalised by −6.0 dB, with the Hi-Res logo supplied
- **THEN** `signal.class` is "hi-res", `delivered.sampleRateHz` is 96000, `changes` is `[{"kind": "normalised", "gainDb": -6.0}]` and `hiResLogoUrl` is set

#### Scenario: Upsampling stays lossless
- **WHEN** the source delivers FLAC 16/44.1 and Music Assistant sends FLAC 24/96
- **THEN** `signal.class` is "lossless", `hiResLogoUrl` is `null` and `changes` starts with `{"kind": "resampled"}`

#### Scenario: Downsampled Hi-Res
- **WHEN** the source delivers FLAC 24/192 and Music Assistant sends FLAC 16/48
- **THEN** `signal.class` is "lossless"

#### Scenario: Native service
- **WHEN** the player plays Spotify at 320 kbps without a route
- **THEN** `signal.class` is "lossy", `source.bitrate` is 320000, `delivered` is `null` and `changes` is empty

#### Scenario: Quality not reported
- **WHEN** a session plays without a reported quality
- **THEN** `signal.class` is "unknown" and `source` is `null`

#### Scenario: Input
- **WHEN** an input plays
- **THEN** `signal` is `null`

### Requirement: Speakers and outputs
The snapshot SHALL contain `speakers`, the other speakers playing the same
session, each with `name`, `kind` (`speaker` or `computer`), `playing`,
and `quality` (the format it receives, or `null`) with `class`, the lower
of the source's class and the class of what it receives, so a speaker fed
upsampled CD quality is not Hi-Res; and
`outputs`, the player's own outputs, each with `name` and `kind`
(`speaker` or `subwoofer`). Both SHALL be empty lists when there are none.

#### Scenario: Recorded group
- **WHEN** the session plays to two other speakers, "Kitchen" receiving PCM 16/44.1 and "Office" FLAC 24/44.1, and the player has the output speaker "Example Speaker" and a subwoofer
- **THEN** `speakers` has "Kitchen" (`kind` `speaker`, `quality.bitDepth` 16, `quality.codec` "PCM") and "Office" (`kind` `computer`), and `outputs` is `[{"name": "Example Speaker", "kind": "speaker"}, {"name": "Subwoofer", "kind": "subwoofer"}]`

#### Scenario: Padded CD quality is not Hi-Res
- **WHEN** the source is FLAC 16/44.1 and the speaker "Office" receives FLAC 24/44.1
- **THEN** its `quality.class` is "lossless"

#### Scenario: Playing alone
- **WHEN** the player plays alone with no outputs configured or reported
- **THEN** `speakers` and `outputs` are `[]`

### Requirement: The maker's mark
The snapshot's `device` SHALL contain `markUrl`, the URL of the maker's mark
(`<maker>-mark.svg` or `.png` in the brand assets folder), or `null` when
none is supplied; served like the other brand logos.

#### Scenario: Mark supplied
- **WHEN** the device's brand is bluesound and `bluesound-mark.svg` is in the brand assets folder
- **THEN** `device.markUrl` is `/api/v1/logos/bluesound-mark?v=<version>`

#### Scenario: No mark
- **WHEN** no mark is supplied
- **THEN** `device.markUrl` is `null`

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
