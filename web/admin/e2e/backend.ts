import { type ChildProcess, spawn } from 'node:child_process'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const BINARY =
  process.env.JUKELIGHT_BIN ??
  fileURLToPath(new URL('../../../target/debug/jukelight', import.meta.url))

export interface Backend {
  url: string
  stop: () => void
}

async function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.listen(0, '127.0.0.1', () => {
      const address = server.address()
      server.close(() =>
        typeof address === 'object' && address ? resolve(address.port) : reject(new Error('no port')),
      )
    })
  })
}

/** Starts the backend with a fresh data folder and `env`. */
export async function startBackend(env: Record<string, string> = {}): Promise<Backend> {
  if (!existsSync(BINARY)) {
    throw new Error(`${BINARY} not found: run \`cargo build\` first (or set JUKELIGHT_BIN)`)
  }
  const port = await freePort()
  const data = mkdtempSync(join(tmpdir(), 'jukelight-admin-e2e-'))
  const child: ChildProcess = spawn(BINARY, [], {
    env: {
      PATH: process.env.PATH ?? '',
      HTTP_PORT: String(port),
      DATA_DIR: data,
      LOG_LEVEL: 'warn',
      ...env,
    },
    stdio: 'inherit',
  })
  const stop = () => {
    child.kill()
    rmSync(data, { recursive: true, force: true })
  }
  const url = `http://127.0.0.1:${port}`
  const deadline = Date.now() + 15_000
  while (Date.now() < deadline) {
    try {
      if ((await fetch(`${url}/api/v1/setup`)).ok) return { url, stop }
    } catch {
      // Not listening yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  stop()
  throw new Error(`backend on port ${port} did not start`)
}
