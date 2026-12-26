import { Clock } from './Clock'

/** Setup to finish: where, and the code when this browser may see it. */
export interface FinishSetup {
  address: string
  code?: string | undefined
}

/** Nothing plays: the time. The player's name is in the signature, once
 * the first snapshot has named the player. On an install upgraded without
 * an admin yet, one line says where to finish setup. */
export function IdleScreen({ finishSetup }: { finishSetup?: FinishSetup | null }) {
  return (
    <main className="grid h-full place-items-center text-center motion-safe:animate-fade-in">
      <div>
        <Clock />
        <p className="mt-[1vmin] text-idle text-kiosk-text/55">
          nothing playing
        </p>
        {finishSetup && (
          <p data-testid="finish-setup" className="mt-[4vmin] text-idle text-kiosk-text/55">
            Finish setup at {finishSetup.address}
            {finishSetup.code && (
              <>
                {' · code '}
                <span className="font-mono tracking-[0.12em] text-kiosk-text/80">
                  {finishSetup.code}
                </span>
              </>
            )}
          </p>
        )}
      </div>
    </main>
  )
}
