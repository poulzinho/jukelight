import { vi } from 'vitest'
import type { FoundPlayer, ProbedPlayer, Settings } from '../api.ts'

/** What the fake backend holds; tests read and change it. */
export interface BackendState {
  admin: boolean
  loggedIn: boolean
  /** Given to the app as if it ran on Jukelight's own machine. */
  code?: string | undefined
  players: FoundPlayer[]
  /** A tested host's answer, or why the test failed. */
  probe: (host: string) => ProbedPlayer | 'no-answer' | 'not-a-player'
  settings: Settings
  saved: unknown[]
  /** Requests ("GET /api/v1/...") that fail as if Jukelight's storage did. */
  failing: string[]
  /** When set, a player test answers only once this settles. */
  probeGate?: Promise<void> | undefined
}

export const EXAMPLE_PLAYERS: FoundPlayer[] = [
  { name: 'Example Kitchen Player', host: '192.168.1.41', port: 11000 },
  { name: 'Example Player', host: '192.168.1.40', port: 11000 },
]

export function defaultSettings(): Settings {
  return {
    player: null,
    graceMinutes: 10,
    inputLimitMinutes: 90,
    speakerNames: {},
    outputSpeaker: null,
  }
}

function json(status: number, body: unknown): Response {
  return new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

/** Replaces `fetch` with a backend that follows the admin API. */
export function fakeBackend(overrides: Partial<BackendState> = {}): BackendState {
  const state: BackendState = {
    admin: false,
    loggedIn: false,
    players: EXAMPLE_PLAYERS,
    probe: (host) =>
      host === '192.168.1.40' || host === '192.168.1.41'
        ? { name: EXAMPLE_PLAYERS.find((p) => p.host === host)!.name, model: 'Example Model' }
        : 'no-answer',
    settings: defaultSettings(),
    saved: [],
    failing: [],
    ...overrides,
  }

  vi.stubGlobal(
    'fetch',
    vi.fn(async (path: string, init?: RequestInit): Promise<Response> => {
      const method = init?.method ?? 'GET'
      const body = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {}
      const route = `${method} ${path}`
      if (state.failing.includes(route)) return json(500, { reason: 'storage', error: 'storage' })
      if (route === 'GET /api/v1/setup') {
        const player = state.settings.player !== null
        return json(200, {
          state: !state.admin ? 'needs-admin' : player ? 'ready' : 'needs-player',
          player,
          addresses: ['http://jukelight.local:8080/admin'],
          ...(state.code && !state.admin ? { code: state.code } : {}),
        })
      }
      if (route === 'POST /api/v1/admin/setup') {
        if (state.code && body.code !== state.code) {
          return json(403, { reason: 'wrong-code', error: 'wrong code' })
        }
        state.admin = true
        state.loggedIn = true
        return json(201, null)
      }
      if (route === 'POST /api/v1/admin/login') {
        if (body.password !== 'example-password') {
          return json(401, { reason: 'wrong-credentials', error: 'wrong' })
        }
        state.loggedIn = true
        return json(204, null)
      }
      if (!state.loggedIn) return json(401, { reason: 'not-logged-in', error: 'log in first' })
      switch (route) {
        case 'GET /api/v1/admin/session':
          return json(200, { username: 'admin' })
        case 'POST /api/v1/admin/logout':
          state.loggedIn = false
          return json(204, null)
        case 'GET /api/v1/admin/settings':
          return json(200, state.settings)
        case 'GET /api/v1/admin/players':
          return json(200, { players: state.players })
        case 'POST /api/v1/admin/players/test': {
          await state.probeGate
          const answer = state.probe(String(body.host))
          return typeof answer === 'string'
            ? json(422, { reason: answer, error: answer })
            : json(200, answer)
        }
        case 'PUT /api/v1/admin/settings': {
          const grace = body.graceMinutes
          if (typeof grace === 'number' && grace > 1440) {
            return json(422, {
              errors: [{ field: 'graceMinutes', message: 'expected whole minutes from 0 to 1440' }],
            })
          }
          state.saved.push(body)
          const player = body.player as { host: string; port?: number } | undefined
          state.settings = {
            ...state.settings,
            ...(body as Partial<Settings>),
            ...(player ? { player: { host: player.host, port: player.port ?? 11000 } } : {}),
          }
          return json(200, state.settings)
        }
      }
      return json(404, null)
    }),
  )
  return state
}
