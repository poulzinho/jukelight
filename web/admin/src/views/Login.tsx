import { type FormEvent, useState } from 'react'
import { api } from '../api.ts'
import { Button, Field, Notice, Page } from '../components/ui.tsx'
import { errorMessage } from '../errors.ts'
import { t } from '../messages/t.ts'

export function Login({ onLoggedIn }: { onLoggedIn: () => void }) {
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  async function submit(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError(null)
    try {
      await api.login(username, password)
      onLoggedIn()
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Page title={t('loginTitle')}>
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
          type="password"
          value={password}
          autoComplete="current-password"
          required
          onChange={(event) => setPassword(event.target.value)}
        />
        <Button type="submit" disabled={busy}>
          {t('loginButton')}
        </Button>
      </form>
    </Page>
  )
}
