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
}
