import { type FormEvent, useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, api, type FoundPlayer, type PlayerAddress, type ProbedPlayer } from '../api.ts'
import { Button, Field, Notice, Value } from '../components/ui.tsx'
import { errorMessage, fieldErrors } from '../errors.ts'
import { t } from '../messages/t.ts'

const BLUOS_PORT = 11000

type Search =
  | { kind: 'searching' }
  | { kind: 'done'; players: FoundPlayer[] }
  | { kind: 'failed'; message: string }

/**
 * Finds players on the network, or takes a typed address, and tests the
 * chosen one; `onChoose` gets only a player that answered.
 */
export function PlayerPicker({ onChoose }: { onChoose: (player: PlayerAddress) => Promise<void> }) {
  const [search, setSearch] = useState<Search>({ kind: 'searching' })
  const [host, setHost] = useState('')
  const [port, setPort] = useState(String(BLUOS_PORT))
  const [tested, setTested] = useState<{ address: PlayerAddress; player: ProbedPlayer } | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [fields, setFields] = useState<Record<string, string>>({})
  const [busy, setBusy] = useState(false)
  // Counts tests and edits: an answer for an earlier one is dropped.
  const attempt = useRef(0)

  // Searching is shown from the start, and again for "Search again".
  const searchNetwork = useCallback(() => {
    api.players().then(
      (players) => setSearch({ kind: 'done', players }),
      (failure: unknown) => setSearch({ kind: 'failed', message: `${t('searchFailed')} ${errorMessage(failure)}` }),
    )
  }, [])
  const find = () => {
    setSearch({ kind: 'searching' })
    searchNetwork()
  }

  useEffect(searchNetwork, [searchNetwork])

  /** Forgets a test result once the address it was for is edited. */
  function forgetTest() {
    attempt.current += 1
    setTested(null)
    setProblem(null)
    setBusy(false)
  }

  async function test(address: PlayerAddress) {
    const mine = ++attempt.current
    setBusy(true)
    setTested(null)
    setProblem(null)
    setFields({})
    try {
      const player = await api.testPlayer(address.host, address.port)
      if (mine === attempt.current) setTested({ address, player })
    } catch (failure) {
      if (mine !== attempt.current) return
      if (failure instanceof ApiError && failure.reason === 'no-answer') {
        setProblem(t('noAnswer', { host: address.host }))
      } else if (failure instanceof ApiError && failure.reason === 'not-a-player') {
        setProblem(t('notAPlayer', { host: address.host }))
      } else if (failure instanceof ApiError && failure.fields.length > 0) {
        setFields(fieldErrors(failure))
      } else {
        setProblem(errorMessage(failure))
      }
    } finally {
      if (mine === attempt.current) setBusy(false)
    }
  }

  function testTyped(event: FormEvent) {
    event.preventDefault()
    void test({ host: host.trim(), port: Number(port) || BLUOS_PORT })
  }

  async function choose() {
    if (!tested) return
    setBusy(true)
    try {
      await onChoose(tested.address)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div>
      {search.kind === 'searching' && <Notice kind="info">{t('searching')}</Notice>}
      {search.kind === 'done' && search.players.length === 0 && (
        <Notice kind="info">{t('noPlayerFound')}</Notice>
      )}
      {search.kind === 'done' && search.players.length > 0 && (
        <>
          <h3 className="mb-2 font-medium">{t('playersFound')}</h3>
          <ul className="mb-4 space-y-2">
            {search.players.map((player) => (
              <li key={`${player.host}:${player.port}`}>
                <button
                  type="button"
                  disabled={busy}
                  className="w-full rounded-lg border border-line px-4 py-3 text-left hover:border-accent"
                  onClick={() => void test({ host: player.host, port: player.port })}
                >
                  <span className="block font-medium">
                    <Value>{player.name}</Value>
                  </span>
                  <span className="block text-sm text-muted">
                    <Value>{player.host}</Value>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {search.kind === 'failed' && <Notice kind="error">{search.message}</Notice>}
      {search.kind !== 'searching' && (
        <div className="mb-6">
          <Button variant="secondary" onClick={find}>
            {t('searchAgain')}
          </Button>
        </div>
      )}

      <form onSubmit={testTyped} className="mb-6">
        <h3 className="mb-2 font-medium">{t('typeAddress')}</h3>
        <Field
          label={t('host')}
          hint={t('hostHint')}
          value={host}
          autoComplete="off"
          spellCheck={false}
          error={fields['player.host'] && <Value>{fields['player.host']}</Value>}
          onChange={(event) => {
            setHost(event.target.value)
            forgetTest()
          }}
        />
        <Field
          label={t('port')}
          type="number"
          min={1}
          max={65535}
          value={port}
          error={fields['player.port'] && <Value>{fields['player.port']}</Value>}
          onChange={(event) => {
            setPort(event.target.value)
            forgetTest()
          }}
        />
        <Button type="submit" variant="secondary" disabled={busy || host.trim() === ''}>
          {busy ? t('testing') : t('test')}
        </Button>
      </form>

      {problem && <Notice kind="error">{problem}</Notice>}
      {tested && (
        <div className="mb-4 rounded-lg border border-success p-4">
          <p className="mb-1">{t('playerAnswers')}</p>
          <p className="text-lg font-semibold">
            <Value>{tested.player.name}</Value>
          </p>
          {tested.player.model && (
            <p className="mb-3 text-sm text-muted">
              {t('model')} <Value>{tested.player.model}</Value>
            </p>
          )}
          <Button disabled={busy} onClick={() => void choose()}>
            {t('usePlayer')}
          </Button>
        </div>
      )}
    </div>
  )
}
