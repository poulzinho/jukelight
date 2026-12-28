// Spec: kiosk-display, "Set me up screen" ("Setup finished": within 5
// seconds, without a reload).
import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Setup } from './api'
import { SETUP_REQUEST_DEADLINE_MS, useSetup } from './useSetup'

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

// Found in review (#68): a request that never answered stopped the polling.
test('a request whose answer never comes is given up, and polling goes on', async () => {
  const { result } = renderHook(() => useSetup())
  await advance(0)
  fetchSetup.mockImplementationOnce(() => new Promise<Response>(() => {}))
  await advance(5000)
  answer = { state: 'ready', player: true, addresses: [] }
  await advance(SETUP_REQUEST_DEADLINE_MS + 5000)
  expect(result.current?.state).toBe('ready')
})

test('a request whose body never comes is given up, and polling goes on', async () => {
  const { result } = renderHook(() => useSetup())
  await advance(0)
  fetchSetup.mockImplementationOnce(async () => {
    const response = new Response('{}', { status: 200 })
    response.json = () => new Promise(() => {})
    return response
  })
  await advance(5000)
  answer = { state: 'ready', player: true, addresses: [] }
  await advance(SETUP_REQUEST_DEADLINE_MS + 5000)
  expect(result.current?.state).toBe('ready')
})

test('the request is aborted at its deadline', async () => {
  let signal: AbortSignal | undefined
  fetchSetup.mockImplementationOnce((_url?: unknown, init?: RequestInit) => {
    signal = init?.signal ?? undefined
    return new Promise<Response>(() => {})
  })
  renderHook(() => useSetup())
  await advance(SETUP_REQUEST_DEADLINE_MS)
  expect(signal?.aborted).toBe(true)
})
