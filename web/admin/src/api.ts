/** The backend's admin API, typed. Same origin: the session is a cookie. */

export type SetupState = 'needs-admin' | 'needs-player' | 'ready'

export interface Setup {
  state: SetupState
  player: boolean
  addresses: string[]
  code?: string
}

export interface PlayerAddress {
  host: string
  port: number
}

export interface Settings {
  player: PlayerAddress | null
  graceMinutes: number
  inputLimitMinutes: number
  speakerNames: Record<string, string>
  outputSpeaker: string | null
}

/** A change: a missing key keeps a setting; `null` clears it. */
export type SettingsChange = Partial<{
  player: { host: string; port?: number } | null
  graceMinutes: number
  inputLimitMinutes: number
  speakerNames: Record<string, string>
  outputSpeaker: string | null
}>

export interface FoundPlayer {
  name: string
  host: string
  port: number
}

export interface ProbedPlayer {
  name: string
  model: string | null
}

/** Whether a Music Assistant token is stored; never the token itself. */
export type TokenState = 'set' | 'not-set' | 'unreadable'

export interface MusicAssistantStatus {
  address: string | null
  token: TokenState
}

export interface FoundServer {
  name: string
  address: string
}

/** Connecting: log in once, or paste a token. */
export type MusicAssistantConnect =
  | { address: string; username: string; password: string }
  | { address: string; token: string }

/** The smart plug; never its password. */
export interface PlugStatus {
  kind: 'shelly' | null
  address: string | null
  password: TokenState
}

/** A plug that answered a test. */
export interface ProbedPlug {
  generation: number
  model: string
  authentication: boolean
}

export interface AgentTokenStatus {
  exists: boolean
  createdAt: number | null
}

/** The only answer that ever holds the agent token. */
export interface NewAgentToken {
  token: string
  createdAt: number
}

export interface FieldError {
  field: string
  message: string
}

/** A refused request: the reason (an error key) or the refused fields. */
export class ApiError extends Error {
  readonly status: number
  readonly reason: string
  readonly fields: FieldError[]

  constructor(status: number, reason: string, fields: FieldError[] = []) {
    super(reason)
    this.status = status
    this.reason = reason
    this.fields = fields
  }
}

/** Sent on `window` when an admin request finds the session ended. */
export const SESSION_ENDED = 'jukelight:session-ended'

/** Admin requests that answer 401 without a session ending. */
const NO_SESSION_NEEDED = ['/api/v1/admin/session', '/api/v1/admin/login', '/api/v1/admin/setup']

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  let response: Response
  try {
    response = await fetch(path, {
      method,
      credentials: 'same-origin',
      headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    })
  } catch {
    throw new ApiError(0, 'network')
  }
  const text = await response.text()
  const data: unknown = text ? safeJson(text) : null
  if (
    response.status === 401 &&
    path.startsWith('/api/v1/admin/') &&
    !NO_SESSION_NEEDED.includes(path)
  ) {
    // Logged out in another tab, or the admin was removed: back to login.
    window.dispatchEvent(new Event(SESSION_ENDED))
  }
  if (!response.ok) {
    const problem = (data ?? {}) as { reason?: string; errors?: FieldError[] }
    throw new ApiError(response.status, problem.reason ?? 'unknown', problem.errors ?? [])
  }
  return data as T
}

function safeJson(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return null
  }
}

export const api = {
  setup: () => request<Setup>('GET', '/api/v1/setup'),
  /** The admin's username, or `null` when not logged in. */
  session: async (): Promise<string | null> => {
    try {
      return (await request<{ username: string }>('GET', '/api/v1/admin/session')).username
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) return null
      throw error
    }
  },
  createAdmin: (username: string, password: string, code: string) =>
    request<null>('POST', '/api/v1/admin/setup', { username, password, code }),
  login: (username: string, password: string) =>
    request<null>('POST', '/api/v1/admin/login', { username, password }),
  logout: () => request<null>('POST', '/api/v1/admin/logout', {}),
  settings: () => request<Settings>('GET', '/api/v1/admin/settings'),
  saveSettings: (change: SettingsChange) =>
    request<Settings>('PUT', '/api/v1/admin/settings', change),
  players: async () =>
    (await request<{ players: FoundPlayer[] }>('GET', '/api/v1/admin/players')).players,
  testPlayer: (host: string, port: number) =>
    request<ProbedPlayer>('POST', '/api/v1/admin/players/test', { host, port }),
  musicAssistant: () => request<MusicAssistantStatus>('GET', '/api/v1/admin/music-assistant'),
  musicAssistantServers: async () =>
    (await request<{ servers: FoundServer[] }>('GET', '/api/v1/admin/music-assistant/servers'))
      .servers,
  connectMusicAssistant: (connect: MusicAssistantConnect) =>
    request<MusicAssistantStatus>('POST', '/api/v1/admin/music-assistant', connect),
  disconnectMusicAssistant: () =>
    request<MusicAssistantStatus>('DELETE', '/api/v1/admin/music-assistant', {}),
  plug: () => request<PlugStatus>('GET', '/api/v1/admin/plug'),
  /** Without a password, the stored one stays. */
  storePlug: (address: string, password?: string) =>
    request<PlugStatus>('PUT', '/api/v1/admin/plug', {
      kind: 'shelly',
      address,
      ...(password ? { password } : {}),
    }),
  removePlug: () => request<PlugStatus>('DELETE', '/api/v1/admin/plug', {}),
  testPlug: (address: string) => request<ProbedPlug>('POST', '/api/v1/admin/plug/test', { address }),
  agentToken: () => request<AgentTokenStatus>('GET', '/api/v1/admin/agent-token'),
  createAgentToken: () => request<NewAgentToken>('POST', '/api/v1/admin/agent-token', {}),
}
