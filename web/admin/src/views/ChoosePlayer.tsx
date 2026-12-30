import { useState } from 'react'
import { api, type PlayerAddress } from '../api.ts'
import { Notice, Page } from '../components/ui.tsx'
import { errorMessage } from '../errors.ts'
import { t } from '../messages/t.ts'
import { PlayerPicker } from './PlayerPicker.tsx'

/** Wizard step 2: the player. */
export function ChoosePlayer({ onSaved }: { onSaved: () => void }) {
  const [error, setError] = useState<string | null>(null)

  async function save(player: PlayerAddress) {
    setError(null)
    try {
      await api.saveSettings({ player })
      onSaved()
    } catch (failure) {
      setError(errorMessage(failure))
    }
  }

  return (
    <Page title={t('playerTitle')} step={t('step', { step: 2 })}>
      <p className="mb-6 text-muted">{t('playerIntro')}</p>
      {error && <Notice kind="error">{error}</Notice>}
      <PlayerPicker onChoose={save} />
    </Page>
  )
}
