// Spec: kiosk-display, "Set me up screen" ("Setup finished": within 5
// seconds, without a reload).
import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Setup } from './api'
import { useSetup } from './useSetup'

let answer: Setup
const fetchSetup = vi.fn(async () => new Response(JSON.stringify(answer), { status: 200 }))

beforeEach(() => {
  vi.useFakeTimers()
  answer = { state: 'needs-admin', player: false, addresses: [] }
  fetchSetup.mockClear()
  vi.stubGlobal('fetch', fetchSetup)
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

test('asks at once, from the setup endpoint', async () => {
  const { result } = renderHook(() => useSetup())
  await advance(0)
  expect(fetchSetup).toHaveBeenCalledWith('/api/v1/setup', expect.anything())
  expect(result.current?.state).toBe('needs-admin')
})

test('setup finished: seen within 5 seconds', async () => {
  const { result } = renderHook(() => useSetup())
  await advance(0)
  answer = { state: 'ready', player: true, addresses: [] }
  await advance(5000)
  expect(result.current?.state).toBe('ready')
})

test('once ready, asks only every minute', async () => {
  answer = { state: 'ready', player: true, addresses: [] }
  renderHook(() => useSetup())
  await advance(0)
  const asked = fetchSetup.mock.calls.length
  await advance(30_000)
  expect(fetchSetup.mock.calls.length).toBe(asked)
  await advance(30_000)
  expect(fetchSetup.mock.calls.length).toBe(asked + 1)
})

test('a failed request keeps the last answer and asks again', async () => {
  const { result } = renderHook(() => useSetup())
  await advance(0)
  fetchSetup.mockRejectedValueOnce(new Error('down'))
  await advance(5000)
  expect(result.current?.state).toBe('needs-admin')
  await advance(5000)
  expect(fetchSetup.mock.calls.length).toBeGreaterThanOrEqual(3)
})
