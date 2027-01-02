import { type FormEvent, useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, api, type FoundServer, type MusicAssistantStatus } from '../api.ts'
import { Button, Field, Notice, Value } from '../components/ui.tsx'
import { errorMessage, fieldErrors } from '../errors.ts'
import type { MessageKey } from '../messages/en.ts'
import { t } from '../messages/t.ts'

type Search =
  | { kind: 'searching' }
  | { kind: 'done'; servers: FoundServer[] }
  | { kind: 'failed'; message: string }

type How = 'login' | 'token'

/** The message for a refused connect, by the API's reason. */
const REASONS: Record<string, MessageKey> = {
  'no-answer': 'maNoAnswer',
  'not-music-assistant': 'maNotMusicAssistant',
  'wrong-credentials': 'maWrongCredentials',
  'not-allowed': 'maNotAllowed',
  'token-refused': 'maTokenRefused',
  overtaken: 'maOvertaken',
}

/**
 * Connects Music Assistant: a found server or a typed address, then a
 * login (used once to create a token) or a pasted token. Used by the
 * wizard and the settings page. The password and the token leave the form
 * after every attempt.
 *
 * `onStored` gets every connection Jukelight stored, even one the form no
 * longer waits for (the address was edited, or the form closed), so what
 * is shown matches what is stored. `onConnected` follows only the current
 * attempt of an open form.
 */
export function MusicAssistantConnect({
  onConnected,
  onStored,
}: {
  onConnected: (status: MusicAssistantStatus) => void
  onStored?: (status: MusicAssistantStatus) => void
}) {
  const [search, setSearch] = useState<Search>({ kind: 'searching' })
  const [address, setAddress] = useState('')
  const [how, setHow] = useState<How>('login')
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [token, setToken] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [fields, setFields] = useState<Record<string, string>>({})
  const [busy, setBusy] = useState(false)
  // Counts attempts and edits: an answer for an earlier one is dropped.
  const attempt = useRef(0)

  const searchNetwork = useCallback(() => {
    api.musicAssistantServers().then(
      (servers) => setSearch({ kind: 'done', servers }),
      (failure: unknown) =>
        setSearch({ kind: 'failed', message: `${t('maSearchFailed')} ${errorMessage(failure)}` }),
    )
  }, [])
  useEffect(searchNetwork, [searchNetwork])
  // A closed form waits for nothing: its answers change no form.
  useEffect(
    () => () => {
      attempt.current += 1
    },
    [],
  )

  function editAddress(next: string) {
    attempt.current += 1
    setAddress(next)
    setProblem(null)
    setFields({})
    setBusy(false)
  }

  async function connect(event: FormEvent) {
    event.preventDefault()
    const mine = ++attempt.current
    const target = address.trim()
    const connect =
      how === 'login'
        ? { address: target, username: username.trim(), password }
        : { address: target, token: token.trim() }
    // Neither stays in the form, whatever the answer.
    setPassword('')
    setToken('')
    setBusy(true)
    setProblem(null)
    setFields({})
    try {
      const status = await api.connectMusicAssistant(connect)
      onStored?.(status)
      if (mine === attempt.current) onConnected(status)
    } catch (failure) {
      if (mine !== attempt.current) return
      const key = failure instanceof ApiError ? REASONS[failure.reason] : undefined
      if (key) {
        setProblem(t(key, { address: target }))
      } else if (failure instanceof ApiError && failure.fields.length > 0) {
        setFields(fieldErrors(failure))
      } else {
        setProblem(errorMessage(failure))
      }
    } finally {
      if (mine === attempt.current) setBusy(false)
    }
  }

  const ready =
    address.trim() !== '' &&
    (how === 'login' ? username.trim() !== '' && password !== '' : token.trim() !== '')

  return (
    <div>
      {search.kind === 'searching' && <Notice kind="info">{t('maSearching')}</Notice>}
      {search.kind === 'done' && search.servers.length === 0 && (
        <Notice kind="info">{t('maNoneFound')}</Notice>
      )}
      {search.kind === 'done' && search.servers.length > 0 && (
        <>
          <h3 className="mb-2 font-medium">{t('maServersFound')}</h3>
          <ul className="mb-4 space-y-2">
            {search.servers.map((server) => (
              <li key={server.address}>
                <button
                  type="button"
                  disabled={busy}
                  className="w-full rounded-lg border border-line px-4 py-3 text-left hover:border-accent"
                  onClick={() => editAddress(server.address)}
                >
                  <span className="block font-medium">
                    <Value>{server.name}</Value>
                  </span>
                  <span className="block text-sm text-muted">
                    <Value>{server.address}</Value>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {search.kind === 'failed' && <Notice kind="error">{search.message}</Notice>}

      <form onSubmit={connect} noValidate className="mb-6">
        <Field
          label={t('maAddress')}
          hint={t('maAddressHint')}
          value={address}
          autoComplete="off"
          spellCheck={false}
          error={fields['address'] && <Value>{fields['address']}</Value>}
          onChange={(event) => editAddress(event.target.value)}
        />
        <fieldset className="mb-4">
          <legend className="mb-2 font-medium">{t('maHow')}</legend>
          <div className="flex gap-2">
            <Button
              variant={how === 'login' ? 'primary' : 'secondary'}
              aria-pressed={how === 'login'}
              onClick={() => setHow('login')}
            >
              {t('maLogIn')}
            </Button>
            <Button
              variant={how === 'token' ? 'primary' : 'secondary'}
              aria-pressed={how === 'token'}
              onClick={() => setHow('token')}
            >
              {t('maPasteToken')}
            </Button>
          </div>
        </fieldset>
        {how === 'login' ? (
          <>
            <Field
              label={t('maUsername')}
              hint={t('maUsernameHint')}
              value={username}
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => setUsername(event.target.value)}
            />
            <Field
              label={t('maPassword')}
              hint={t('maPasswordHint')}
              type="password"
              value={password}
              autoComplete="off"
              onChange={(event) => setPassword(event.target.value)}
            />
          </>
        ) : (
          <Field
            label={t('maToken')}
            hint={t('maTokenHint')}
            type="password"
            value={token}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => setToken(event.target.value)}
          />
        )}
        {problem && <Notice kind="error">{problem}</Notice>}
        <Button type="submit" disabled={busy || !ready}>
          {busy ? t('maConnecting') : t('maConnect')}
        </Button>
      </form>
    </div>
  )
}
