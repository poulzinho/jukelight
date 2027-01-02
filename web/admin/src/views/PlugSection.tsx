import { type FormEvent, useEffect, useRef, useState } from 'react'
import { ApiError, api, type PlugStatus, type ProbedPlug } from '../api.ts'
import { Button, Field, Notice, Section, Value } from '../components/ui.tsx'
import { errorMessage, fieldErrors } from '../errors.ts'
import type { MessageKey } from '../messages/en.ts'
import { t } from '../messages/t.ts'

/** The message for a failed test, by the API's reason. */
const TEST_REASONS: Record<string, MessageKey> = {
  'no-answer': 'plugNoAnswer',
  'not-a-shelly': 'plugNotAShelly',
  'shelly-gen-1': 'plugGen1',
}

/**
 * The settings page's smart plug section. Jukelight never switches the
 * plug; it keeps the settings the display agent uses. The password field
 * stays empty: typing a password replaces the stored one.
 */
export function PlugSection() {
  const [status, setStatus] = useState<PlugStatus | null>(null)
  const [address, setAddress] = useState('')
  const [password, setPassword] = useState('')
  const [tested, setTested] = useState<ProbedPlug | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [fields, setFields] = useState<Record<string, string>>({})
  const [notice, setNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  // Counts tests and edits: a test answer for an earlier address is dropped.
  const attempt = useRef(0)

  function show(next: PlugStatus) {
    setStatus(next)
    setAddress(next.address ?? '')
  }

  useEffect(() => {
    api
      .plug()
      .then(show)
      .catch((failure: unknown) => setProblem(errorMessage(failure)))
  }, [])

  function editAddress(next: string) {
    attempt.current += 1
    setAddress(next)
    setTested(null)
    setProblem(null)
    setFields({})
  }

  async function test() {
    const mine = ++attempt.current
    const target = address.trim()
    setBusy(true)
    setTested(null)
    setProblem(null)
    setNotice(null)
    setFields({})
    try {
      const plug = await api.testPlug(target)
      if (mine === attempt.current) setTested(plug)
    } catch (failure) {
      if (mine !== attempt.current) return
      const key = failure instanceof ApiError ? TEST_REASONS[failure.reason] : undefined
      if (key) setProblem(t(key, { address: target }))
      else if (failure instanceof ApiError && failure.fields.length > 0) setFields(fieldErrors(failure))
      else setProblem(errorMessage(failure))
    } finally {
      if (mine === attempt.current) setBusy(false)
    }
  }

  async function save(event: FormEvent) {
    event.preventDefault()
    const typed = password
    setPassword('')
    setBusy(true)
    setProblem(null)
    setNotice(null)
    setFields({})
    try {
      show(await api.storePlug(address.trim(), typed === '' ? undefined : typed))
      setNotice(t('plugSaved'))
    } catch (failure) {
      const refused = fieldErrors(failure)
      if (Object.keys(refused).length > 0) setFields(refused)
      else setProblem(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  async function remove() {
    setBusy(true)
    setProblem(null)
    setNotice(null)
    try {
      show(await api.removePlug())
      setTested(null)
      setNotice(t('plugRemoved'))
    } catch (failure) {
      setProblem(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  const passwordState =
    status?.password === 'set'
      ? t('plugPasswordSet')
      : status?.password === 'unreadable'
        ? null
        : t('plugPasswordNotSet')

  return (
    <Section title={t('plugSection')}>
      <p className="mb-4 text-sm text-muted">{t('plugIntro')}</p>
      {notice && <Notice kind="success">{notice}</Notice>}
      {status && (
        <>
          {status.address ? (
            <p className="mb-2">
              {t('plugCurrent')} <Value>{status.address}</Value>
            </p>
          ) : (
            <p className="mb-2">{t('plugNone')}</p>
          )}
          <p className="mb-2 text-sm text-muted">{t('plugKind')}</p>
          {status.address && passwordState && <p className="mb-4 text-sm">{passwordState}</p>}
          {status.password === 'unreadable' && <Notice kind="error">{t('plugPasswordUnreadable')}</Notice>}
          <form onSubmit={save} noValidate>
            <Field
              label={t('plugAddress')}
              hint={t('plugAddressHint')}
              value={address}
              autoComplete="off"
              spellCheck={false}
              error={fields['address'] && <Value>{fields['address']}</Value>}
              onChange={(event) => editAddress(event.target.value)}
            />
            <Field
              label={t('plugPassword')}
              hint={t('plugPasswordHint')}
              type="password"
              value={password}
              autoComplete="off"
              onChange={(event) => setPassword(event.target.value)}
            />
            {tested && (
              <div className="mb-4 rounded-lg border border-success p-4">
                <p>{t('plugAnswers', { generation: tested.generation, model: tested.model })}</p>
                <p className="text-sm text-muted">
                  {tested.authentication ? t('plugAuthenticationOn') : t('plugAuthenticationOff')}
                </p>
              </div>
            )}
            {problem && <Notice kind="error">{problem}</Notice>}
            <div className="flex flex-wrap gap-2">
              <Button variant="secondary" disabled={busy || address.trim() === ''} onClick={() => void test()}>
                {busy ? t('plugTesting') : t('plugTest')}
              </Button>
              <Button type="submit" disabled={busy || address.trim() === ''}>
                {t('plugSave')}
              </Button>
              {status.address && (
                <Button variant="secondary" disabled={busy} onClick={() => void remove()}>
                  {t('plugRemove')}
                </Button>
              )}
            </div>
          </form>
        </>
      )}
    </Section>
  )
}
