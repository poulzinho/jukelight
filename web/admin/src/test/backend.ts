import { vi } from 'vitest'
import type {
  AgentTokenStatus,
  FoundPlayer,
  FoundServer,
  MusicAssistantStatus,
  PlugStatus,
  ProbedPlayer,
  ProbedPlug,
  Settings,
} from '../api.ts'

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
  /** The stored Music Assistant connection, as the API shows it. */
  musicAssistant: MusicAssistantStatus
  servers: FoundServer[]
  /** What a connect answers: the reason it fails, or `null` when it works. */
  connectFails: (body: Record<string, unknown>) => string | null
  /** Connect requests as sent, passwords and tokens included. */
  connects: Record<string, unknown>[]
  /** When set, a connect answers only once this settles. */
  connectGate?: Promise<void> | undefined
  plug: PlugStatus
  /** A tested plug address's answer, or why the test failed. */
  plugProbe: (address: string) => ProbedPlug | 'no-answer' | 'not-a-shelly' | 'shelly-gen-1'
  /** Plug stores as sent, passwords included. */
  plugStores: Record<string, unknown>[]
  agentToken: AgentTokenStatus
  /** The tokens created, in order. */
  agentTokens: string[]
}

export const EXAMPLE_SERVERS: FoundServer[] = [
  { name: 'Music Assistant', address: 'http://192.168.1.50:8095' },
]

/** The example password and token Music Assistant accepts. */
export const MA_PASSWORD = 'example-ma-password'
export const MA_TOKEN = 'example-pasted-token'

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
    musicAssistant: { address: null, token: 'not-set' },
    servers: EXAMPLE_SERVERS,
    connectFails: (body) =>
      body.password === MA_PASSWORD || body.token === MA_TOKEN
        ? null
        : 'token' in body
          ? 'token-refused'
          : 'wrong-credentials',
    connects: [],
    plug: { kind: null, address: null, password: 'not-set' },
    plugProbe: (address) =>
      address === '192.168.1.60'
        ? { generation: 3, model: 'S3PL-30110EU', authentication: true }
        : address === '192.168.1.61'
          ? 'shelly-gen-1'
          : address === '192.168.1.62'
            ? 'not-a-shelly'
            : 'no-answer',
    plugStores: [],
    agentToken: { exists: false, createdAt: null },
    agentTokens: [],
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
        case 'GET /api/v1/admin/music-assistant':
          return json(200, state.musicAssistant)
        case 'GET /api/v1/admin/music-assistant/servers':
          return json(200, { servers: state.servers })
        case 'POST /api/v1/admin/music-assistant': {
          state.connects.push(body)
          await state.connectGate
          if (!String(body.address ?? '').startsWith('http')) {
            return json(422, {
              errors: [{ field: 'address', message: 'an http:// or https:// address with a host' }],
            })
          }
          const reason = state.connectFails(body)
          if (reason) return json(422, { reason, error: reason })
          state.musicAssistant = { address: String(body.address), token: 'set' }
          return json(200, state.musicAssistant)
        }
        case 'DELETE /api/v1/admin/music-assistant':
          state.musicAssistant = { address: null, token: 'not-set' }
          return json(200, state.musicAssistant)
        case 'GET /api/v1/admin/plug':
          return json(200, state.plug)
        case 'PUT /api/v1/admin/plug': {
          state.plugStores.push(body)
          const address = String(body.address ?? '').trim()
          if (address === '' || address.includes(':') || address.includes('/')) {
            return json(422, {
              errors: [{ field: 'address', message: 'a host name or IP address, without a port, http:// or a path' }],
            })
          }
          const password = body.password ? 'set' : state.plug.password
          state.plug = { kind: 'shelly', address, password }
          return json(200, state.plug)
        }
        case 'DELETE /api/v1/admin/plug':
          state.plug = { kind: null, address: null, password: 'not-set' }
          return json(200, state.plug)
        case 'POST /api/v1/admin/plug/test': {
          const answer = state.plugProbe(String(body.address))
          return typeof answer === 'string'
            ? json(422, { reason: answer, error: answer })
            : json(200, answer)
        }
        case 'GET /api/v1/admin/agent-token':
          return json(200, state.agentToken)
        case 'POST /api/v1/admin/agent-token': {
          const token = `${state.agentTokens.length + 1}`.padStart(64, 'a')
          state.agentTokens.push(token)
          state.agentToken = { exists: true, createdAt: 1_767_225_600_000 }
          return json(201, { token, createdAt: state.agentToken.createdAt })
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
