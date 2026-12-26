import type { Player, Setup } from './api'
import { Artwork } from './components/Artwork'
import { Backdrop } from './components/Backdrop'
import { ConnectionIndicator } from './components/ConnectionIndicator'
import { DeviceSignature } from './components/DeviceSignature'
import { type FinishSetup, IdleScreen } from './components/IdleScreen'
import { InputScreen } from './components/InputScreen'
import { Dim, PauseSymbol } from './components/PauseOverlay'
import { Progress, ProgressSlot } from './components/Progress'
import { SetMeUpScreen } from './components/SetMeUpScreen'
import { SignalDiagram } from './components/SignalDiagram'
import { TextSwap } from './components/TextSwap'
import { TrackInfo } from './components/TrackInfo'
import { UpNext } from './components/UpNext'
import { useAlbumColours } from './useAlbumColours'
import type { Connection } from './usePlayer'

interface Props {
  player: Player | null
  connection: Connection
  clockOffsetMs: number
  /** The setup state; `null` until known, then the usual screens. */
  setup?: Setup | null
}

/** "Set me up" while no player is set: not one stored, nor a fake one. */
function needsSetUp(setup: Setup | null | undefined): setup is Setup {
  return Boolean(
    setup && (setup.state === 'needs-player' || (setup.state === 'needs-admin' && !setup.player)),
  )
}

/** On an install upgraded without an admin yet: where to finish setup. */
function finishSetupOf(setup: Setup | null | undefined): FinishSetup | null {
  if (!setup || setup.state !== 'needs-admin' || !setup.player) return null
  const address = setup.addresses[0]
  return address ? { address, code: setup.code } : null
}

/** The kiosk screen for one snapshot. */
export function Kiosk({ player, connection, clockOffsetMs, setup = null }: Props) {
  const indicator =
    connection === 'lost' ? 'Reconnecting…' : player && !player.online ? 'Player offline' : null
  const playing = Boolean(player?.track) && player?.state !== 'stopped'
  // The idle screen keeps the default colours.
  useAlbumColours(playing ? (player?.palette ?? null) : null)

  if (needsSetUp(setup)) {
    return (
      <>
        <SetMeUpScreen setup={setup} />
        {indicator === 'Reconnecting…' && <ConnectionIndicator message={indicator} />}
      </>
    )
  }

  return (
    <>
      {player?.input && player.state !== 'stopped' ? (
        <InputScreen player={player} input={player.input} clockOffsetMs={clockOffsetMs} />
      ) : player?.track && playing ? (
        <PlayingScreen player={player} track={player.track} clockOffsetMs={clockOffsetMs} />
      ) : (
        <IdleScreen finishSetup={finishSetupOf(setup)} />
      )}
      {/* On the playing screen the streamer card names the player; elsewhere the signature does. */}
      {player && !(player.track && playing && !player.input) && <DeviceSignature device={player.device} />}
      {indicator && <ConnectionIndicator message={indicator} />}
    </>
  )
}

interface PlayingProps {
  player: Player
  track: NonNullable<Player['track']>
  clockOffsetMs: number
}

/**
 * Names the cover's picture: the same album and artists keep the cover, even
 * though a player may give each song its own image URL. Without an album,
 * the URL decides.
 */
function pictureOf(player: Player, track: NonNullable<Player['track']>): string {
  return track.album ? `${track.album}|${track.artists.join(', ')}` : (player.artUrl ?? '')
}

function PlayingScreen({ player, track, clockOffsetMs }: PlayingProps) {
  const paused = player.state === 'paused'
  const picture = pictureOf(player, track)
  const hasQueue = Boolean(player.queue && player.queue.length > 0)
  return (
    <>
      <Backdrop url={player.backdropUrl} picture={picture} />
      <main
        // In portrait every part has a fixed slot from the top, with "Up
        // next" at the bottom, so changing content never moves the others.
        className="relative grid h-full grid-cols-[auto_1fr] grid-rows-[minmax(0,1fr)] items-center gap-x-columns px-page-x py-page-y motion-safe:animate-fade-in portrait:grid-cols-1 portrait:grid-rows-[auto_1fr] portrait:items-start portrait:justify-items-center portrait:gap-y-stack portrait:pt-[5vh] portrait:pb-[4.5vh]"
      >
        <div className="relative">
          <Artwork
            url={player.artUrl}
            picture={picture}
            label={track.album ?? track.artists.join(', ')}
          />
          {paused && <PauseSymbol />}
        </div>
        <section className="flex max-h-full min-w-0 flex-col portrait:h-full portrait:min-h-0 portrait:w-[min(86vw,42vh)]">
          {/* Only the track text changes for a new track: the old fades out, the new fades in. */}
          <TextSwap name={`${track.title}|${track.artists.join(', ')}|${track.album ?? ''}`}>
            <TrackInfo track={track} />
          </TextSwap>
          {player.position ? (
            <Progress position={player.position} state={player.state} clockOffsetMs={clockOffsetMs} />
          ) : (
            <ProgressSlot />
          )}
          {/* The diagram, and "Up next" beside it when there is a queue; both
              top-aligned, in the room down to the page's bottom margin. */}
          <div
            className={`mt-[5vmin] grid min-h-0 flex-1 grid-rows-[minmax(0,1fr)] items-start text-signal ${
              hasQueue ? 'grid-cols-[19em_minmax(0,1fr)] gap-x-[2.9em]' : 'grid-cols-1'
            }`}
          >
            <SignalDiagram player={player} queue={hasQueue} />
            {hasQueue && player.queue && <UpNext queue={player.queue} current={track} />}
          </div>
        </section>
        {paused && <Dim />}
      </main>
    </>
  )
}
