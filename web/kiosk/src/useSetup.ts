import { useEffect, useState } from 'react'
import { SETUP_URL, type Setup } from './api'

/** While setup isn't finished, its end shows within 5 seconds. */
const WHILE_SETTING_UP_MS = 5_000
/** Once ready, a removed admin (`reset-admin`) shows within a minute. */
const WHEN_READY_MS = 60_000
/** A request that hasn't answered, body included, by then is given up. */
export const SETUP_REQUEST_DEADLINE_MS = 10_000

/** The setup state, asked for now and then; `null` until the first answer. */
export function useSetup(): Setup | null {
  const [setup, setSetup] = useState<Setup | null>(null)

  useEffect(() => {
    let stopped = false
    let timer: ReturnType<typeof setTimeout> | undefined
    let inFlight: AbortController | undefined
    let last: Setup | null = null
    const ask = async () => {
      const controller = new AbortController()
      inFlight = controller
      try {
        last = (await withDeadline(controller, async () => {
          const response = await fetch(SETUP_URL, { cache: 'no-store', signal: controller.signal })
          return response.ok ? ((await response.json()) as Setup) : last
        })) ?? last
        if (!stopped && last) setSetup(last)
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
      inFlight?.abort()
    }
  }, [])

  return setup
}

/**
 * Runs `work`, but gives up (and aborts its request) once the deadline
 * passes, whether the headers or the body are late.
 */
async function withDeadline<T>(controller: AbortController, work: () => Promise<T>): Promise<T> {
  let deadline: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<never>((_, reject) => {
    deadline = setTimeout(() => {
      controller.abort()
      reject(new Error('the setup request took too long'))
    }, SETUP_REQUEST_DEADLINE_MS)
  })
  try {
    return await Promise.race([work(), late])
  } finally {
    clearTimeout(deadline)
  }
}
