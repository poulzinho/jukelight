import { readFileSync } from 'node:fs'
import { type IncomingMessage, type ServerResponse, createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { fileURLToPath } from 'node:url'

/** The example password the fake Music Assistant accepts. */
export const MA_PASSWORD = 'example-ma-password'

export interface Fake {
  /** `127.0.0.1`, where the fake listens. */
  host: string
  port: number
  url: string
  stop: () => Promise<void>
}

async function serve(handle: (request: IncomingMessage, body: string, response: ServerResponse) => void): Promise<Fake> {
  const server = createServer((request, response) => {
    let body = ''
    request.on('data', (chunk: Buffer) => {
      body += chunk.toString()
    })
    request.on('end', () => handle(request, body, response))
  })
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  const { port } = server.address() as AddressInfo
  return {
    host: '127.0.0.1',
    port,
    url: `http://127.0.0.1:${port}`,
    // Jukelight's client keeps connections open for reuse; close them, or
    // `close` waits for them to time out.
    stop: () =>
      new Promise((resolve) => {
        server.close(() => resolve())
        server.closeAllConnections()
      }),
  }
}

/** A BluOS player that answers Jukelight's test, and nothing more. */
export function startFakePlayer(): Promise<Fake> {
  return serve((request, _body, response) => {
    if (request.url === '/SyncStatus') {
      response.writeHead(200, { 'Content-Type': 'text/xml' })
      response.end('<SyncStatus name="Example Player" modelName="Example Model" mac="aa:bb:cc:dd:ee:ff" />')
    } else {
      response.writeHead(404)
      response.end()
    }
  })
}

/** Music Assistant 2.10.6's recorded answers (crates/adapter-music-assistant/tests/fixtures/auth). */
function fixture(name: string): string {
  const path = fileURLToPath(
    new URL(`../../../crates/adapter-music-assistant/tests/fixtures/auth/${name}`, import.meta.url),
  )
  return readFileSync(path, 'utf8')
}

/** A Music Assistant that accepts `jukelight` with `MA_PASSWORD`. */
export function startFakeMusicAssistant(): Promise<Fake> {
  const session = JSON.parse(fixture('login-accepted.json')).token as string
  const longLived = JSON.parse(fixture('token-create.json')) as string
  const json = (response: ServerResponse, status: number, body: string) => {
    response.writeHead(status, { 'Content-Type': 'application/json' })
    response.end(body)
  }
  return serve((request, body, response) => {
    const bearer = (request.headers.authorization ?? '').replace(/^Bearer /, '')
    const sent = body ? (JSON.parse(body) as Record<string, any>) : {}
    if (request.method === 'GET' && request.url === '/info') return json(response, 200, fixture('info.json'))
    if (request.method === 'POST' && request.url === '/auth/login') {
      const ok = sent.credentials?.username === 'jukelight' && sent.credentials?.password === MA_PASSWORD
      return ok
        ? json(response, 200, fixture('login-accepted.json'))
        : json(response, 401, fixture('login-refused.json'))
    }
    if (request.method === 'POST' && request.url === '/api') {
      if (sent.command === 'auth/token/create' && bearer === session) {
        return json(response, 200, fixture('token-create.json'))
      }
      if (sent.command === 'providers' && bearer === longLived) {
        return json(response, 200, fixture('providers.json'))
      }
    }
    response.writeHead(401)
    response.end(fixture('unauthorized.txt'))
  })
}
