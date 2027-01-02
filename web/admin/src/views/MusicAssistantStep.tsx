import { Button, Page } from '../components/ui.tsx'
import { t } from '../messages/t.ts'
import { MusicAssistantConnect } from './MusicAssistant.tsx'

/** Wizard step 3, optional: Music Assistant. */
export function MusicAssistantStep({ onDone }: { onDone: () => void }) {
  return (
    <Page title={t('maTitle')} step={t('step', { step: 3 })}>
      <p className="mb-6 text-muted">{t('maIntro')}</p>
      <MusicAssistantConnect onConnected={onDone} />
      <Button variant="secondary" onClick={onDone}>
        {t('maSkip')}
      </Button>
    </Page>
  )
}
