import { useEffect, useState } from 'react'
import { api, type AgentTokenStatus } from '../api.ts'
import { Button, Notice, Section, Value } from '../components/ui.tsx'
import { errorMessage } from '../errors.ts'
import { t } from '../messages/t.ts'

/**
 * The settings page's display agent section. A new token shows once, in
 * this section's state only: leaving or reloading the page forgets it.
 */
export function AgentTokenSection() {
  const [status, setStatus] = useState<AgentTokenStatus | null>(null)
  const [created, setCreated] = useState<string | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    api
      .agentToken()
      .then(setStatus)
      .catch((failure: unknown) => setProblem(errorMessage(failure)))
  }, [])

  async function create() {
    setBusy(true)
    setProblem(null)
    try {
      const next = await api.createAgentToken()
      setCreated(next.token)
      setStatus({ exists: true, createdAt: next.createdAt })
    } catch (failure) {
      setProblem(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Section title={t('agentSection')}>
      <p className="mb-4 text-sm text-muted">{t('agentIntro')}</p>
      {problem && <Notice kind="error">{problem}</Notice>}
      {status &&
        (status.exists && status.createdAt !== null ? (
          <p className="mb-4">
            {t('agentExists', { date: new Date(status.createdAt).toLocaleString() })}
          </p>
        ) : (
          <p className="mb-4">{t('agentNone')}</p>
        ))}
      {created && (
        <div className="mb-4">
          <label className="mb-1 block font-medium" htmlFor="agent-token-line">
            {t('agentToken')}
          </label>
          <Value>
            <input
              id="agent-token-line"
              readOnly
              value={`JUKELIGHT_AGENT_TOKEN=${created}`}
              className="w-full rounded-lg border border-line bg-page px-3 py-2 font-mono text-sm text-white"
              onFocus={(event) => event.target.select()}
            />
          </Value>
          <p className="mt-1 text-sm text-muted">{t('agentNewHint')}</p>
        </div>
      )}
      {status && (
        <>
          {status.exists && !created && <p className="mb-4 text-sm text-muted">{t('agentReplaces')}</p>}
          <Button variant="secondary" disabled={busy} onClick={() => void create()}>
            {status.exists ? t('agentCreateNew') : t('agentCreate')}
          </Button>
        </>
      )}
    </Section>
  )
}
