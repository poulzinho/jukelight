import { useEffect, useState } from 'react'
import { SETUP_URL, type Setup } from './api'

/** While setup isn't finished, its end shows within 5 seconds. */
const WHILE_SETTING_UP_MS = 5_000
/** Once ready, a removed admin (`reset-admin`) shows within a minute. */
const WHEN_READY_MS = 60_000

/** The setup state, asked for now and then; `null` until the first answer. */
export function useSetup(): Setup | null {
  const [setup, setSetup] = useState<Setup | null>(null)

  useEffect(() => {
    let stopped = false
    let timer: ReturnType<typeof setTimeout> | undefined
    let last: Setup | null = null
    const ask = async () => {
      try {
        const response = await fetch(SETUP_URL, { cache: 'no-store' })
        if (response.ok) {
          last = (await response.json()) as Setup
          if (!stopped) setSetup(last)
        }
      } catch {
        // Keep the last answer; the kiosk's own indicator shows a lost backend.
      }
      if (!stopped) {
        timer = setTimeout(ask, last?.state === 'ready' ? WHEN_READY_MS : WHILE_SETTING_UP_MS)
      }
    }
    void ask()
    return () => {
      stopped = true
      clearTimeout(timer)
    }
  }, [])

  return setup
}
