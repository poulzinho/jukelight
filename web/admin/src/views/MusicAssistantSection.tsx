import { useEffect, useState } from 'react'
import { api, type MusicAssistantStatus } from '../api.ts'
import { Button, Notice, Section, Value } from '../components/ui.tsx'
import { errorMessage } from '../errors.ts'
import { t } from '../messages/t.ts'
import { MusicAssistantConnect } from './MusicAssistant.tsx'

/** The settings page's Music Assistant section. It never shows a token. */
export function MusicAssistantSection() {
  const [status, setStatus] = useState<MusicAssistantStatus | null>(null)
  const [connecting, setConnecting] = useState(false)
  const [notice, setNotice] = useState<{ kind: 'error' | 'success'; text: string } | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    api
      .musicAssistant()
      .then(setStatus)
      .catch((failure: unknown) => setNotice({ kind: 'error', text: errorMessage(failure) }))
  }, [])

  function connected(next: MusicAssistantStatus) {
    setStatus(next)
    setConnecting(false)
    setNotice({ kind: 'success', text: t('maConnected') })
  }

  async function disconnect() {
    setBusy(true)
    setNotice(null)
    try {
      setStatus(await api.disconnectMusicAssistant())
      setNotice({ kind: 'success', text: t('maDisconnected') })
    } catch (failure) {
      setNotice({ kind: 'error', text: errorMessage(failure) })
    } finally {
      setBusy(false)
    }
  }

  const stored = status?.address ?? null
  return (
    <Section title={t('maSection')}>
      {notice && <Notice kind={notice.kind}>{notice.text}</Notice>}
      {status &&
        (stored ? (
          <>
            <p className="mb-2">
              {t('maConnectedTo')} <Value>{stored}</Value>
            </p>
            {status.token === 'set' && <p className="mb-4 text-success">{t('maTokenSet')}</p>}
            {status.token !== 'set' && <Notice kind="error">{t('maTokenUnreadable')}</Notice>}
          </>
        ) : (
          <p className="mb-4">{t('maNotConnected')}</p>
        ))}
      {status &&
        (connecting ? (
          <>
            <MusicAssistantConnect onConnected={connected} onStored={setStatus} />
            <Button variant="secondary" onClick={() => setConnecting(false)}>
              {t('maCancel')}
            </Button>
          </>
        ) : (
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" disabled={busy} onClick={() => setConnecting(true)}>
              {stored ? t('maConnectAgain') : t('maConnectButton')}
            </Button>
            {stored && (
              <Button variant="secondary" disabled={busy} onClick={() => void disconnect()}>
                {t('maDisconnect')}
              </Button>
            )}
          </div>
        ))}
    </Section>
  )
}
