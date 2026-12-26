import { Button, Page } from '../components/ui.tsx'
import { t } from '../messages/t.ts'

export function Done({ onContinue }: { onContinue: () => void }) {
  return (
    <Page title={t('doneTitle')}>
      <p className="mb-6">{t('doneBody')}</p>
      <Button onClick={onContinue}>{t('toSettings')}</Button>
    </Page>
  )
}
