import type { Setup } from '../api'

/**
 * No player is set yet: where to set Jukelight up, the step that remains,
 * and, in the kiosk's own browser, the setup code. Large enough to read
 * from across the room.
 */
export function SetMeUpScreen({ setup }: { setup: Setup }) {
  const step = setup.state === 'needs-admin' ? 'Create the admin' : 'Choose your player'
  return (
    <main className="grid h-full place-items-center px-page-x text-center motion-safe:animate-fade-in">
      <div className="max-w-full">
        <h1 className="text-setup-title font-semibold">Set me up</h1>
        <p className="mt-[2vmin] text-setup-step text-kiosk-text/70">{step}</p>
        <p className="mt-[5vmin] text-setup-text text-kiosk-text/55">
          Open on a phone or computer:
        </p>
        <ul className="mt-[1.5vmin] space-y-[1vmin]">
          {setup.addresses.map((address) => (
            <li key={address} className="text-setup-address break-all">
              {address}
            </li>
          ))}
        </ul>
        {setup.code && (
          <div className="mt-[6vmin]">
            <p className="text-setup-text text-kiosk-text/55">Setup code</p>
            <p
              data-testid="setup-code"
              className="mt-[1vmin] font-mono text-setup-code tracking-[0.12em]"
            >
              {setup.code}
            </p>
          </div>
        )}
      </div>
    </main>
  )
}
