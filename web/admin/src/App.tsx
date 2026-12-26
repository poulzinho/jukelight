import { useCallback, useEffect, useState } from 'react'
import { api, type Setup } from './api.ts'
import { Notice, Page } from './components/ui.tsx'
import { errorMessage } from './errors.ts'
import { t } from './messages/t.ts'
import { ChoosePlayer } from './views/ChoosePlayer.tsx'
import { CreateAdmin } from './views/CreateAdmin.tsx'
import { Done } from './views/Done.tsx'
import { Login } from './views/Login.tsx'
import { SettingsPage } from './views/SettingsPage.tsx'

type Loaded = { setup: Setup; username: string | null }

async function fetchLoaded(): Promise<Loaded> {
  const [setup, username] = await Promise.all([api.setup(), api.session()])
  return { setup, username }
}

/**
 * Leads through setup in order, from the setup state: create the admin,
 * log in, choose the player; once Jukelight is set up, the settings.
 */
export default function App() {
  const [loaded, setLoaded] = useState<Loaded | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [justSetUp, setJustSetUp] = useState(false)

  const load = useCallback(() => {
    fetchLoaded().then(
      (next) => {
        setLoaded(next)
        setError(null)
      },
      (failure: unknown) => setError(errorMessage(failure)),
    )
  }, [])

  useEffect(load, [load])

  if (error) {
    return (
      <Page title={t('appName')}>
        <Notice kind="error">{error}</Notice>
      </Page>
    )
  }
  if (!loaded) return null

  const { setup, username } = loaded
  if (setup.state === 'needs-admin') {
    return <CreateAdmin setup={setup} onCreated={load} />
  }
  if (!username) return <Login onLoggedIn={load} />
  if (setup.state === 'needs-player') {
    return (
      <ChoosePlayer
        onSaved={() => {
          setJustSetUp(true)
          load()
        }}
      />
    )
  }
  if (justSetUp) return <Done onContinue={() => setJustSetUp(false)} />
  return <SettingsPage playerSet={setup.player} onLoggedOut={load} />
}
