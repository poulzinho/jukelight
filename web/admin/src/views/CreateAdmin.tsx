import { type FormEvent, useState } from 'react'
import { api, type Setup } from '../api.ts'
import { Button, Field, Notice, Page } from '../components/ui.tsx'
import { errorMessage } from '../errors.ts'
import { t } from '../messages/t.ts'

/** Wizard step 1: the admin, with the setup code the kiosk shows. */
export function CreateAdmin({ setup, onCreated }: { setup: Setup; onCreated: () => void }) {
  const [username, setUsername] = useState('admin')
  const [password, setPassword] = useState('')
  const [code, setCode] = useState(setup.code ?? '')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function submit(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError(null)
    try {
      await api.createAdmin(username, password, code)
      onCreated()
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Page title={t('createTitle')} step={t('step', { step: 1 })}>
      <p className="mb-6 text-muted">{t('createIntro')}</p>
      <form onSubmit={submit}>
        {error && <Notice kind="error">{error}</Notice>}
        <Field
          label={t('username')}
          value={username}
          autoComplete="username"
          required
          onChange={(event) => setUsername(event.target.value)}
        />
        <Field
          label={t('password')}
          hint={t('passwordHint')}
          type="password"
          value={password}
          autoComplete="new-password"
          minLength={10}
          required
          onChange={(event) => setPassword(event.target.value)}
        />
        {setup.code ? (
          <Notice kind="info">{t('codeFilledIn')}</Notice>
        ) : (
          <Field
            label={t('code')}
            hint={t('codeHint')}
            value={code}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => setCode(event.target.value.toUpperCase())}
          />
        )}
        <Button type="submit" disabled={busy}>
          {t('createButton')}
        </Button>
      </form>
    </Page>
  )
}
