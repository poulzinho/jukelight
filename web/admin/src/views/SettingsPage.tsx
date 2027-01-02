import { type FormEvent, useEffect, useState } from 'react'
import { api, type PlayerAddress, type Settings } from '../api.ts'
import { Button, Field, Notice, Page, RowInput, Section, Value } from '../components/ui.tsx'
import { errorMessage, fieldErrors } from '../errors.ts'
import { t } from '../messages/t.ts'
import { AgentTokenSection } from './AgentTokenSection.tsx'
import { MusicAssistantSection } from './MusicAssistantSection.tsx'
import { PlugSection } from './PlugSection.tsx'
import { PlayerPicker } from './PlayerPicker.tsx'

interface NameRow {
  reported: string
  name: string
}

interface Form {
  grace: string
  inputLimit: string
  names: NameRow[]
  outputSpeaker: string
}

function formOf(settings: Settings): Form {
  return {
    grace: String(settings.graceMinutes),
    inputLimit: String(settings.inputLimitMinutes),
    names: Object.entries(settings.speakerNames).map(([reported, name]) => ({ reported, name })),
    outputSpeaker: settings.outputSpeaker ?? '',
  }
}

/** Whole minutes from 0 to 1440, as Jukelight accepts them; `null` otherwise. */
function minutes(text: string): number | null {
  const value = text.trim()
  if (!/^\d+$/.test(value)) return null
  const number = Number(value)
  return number <= 1440 ? number : null
}

/** What the app refuses before sending: Jukelight's own reasons, by field. */
function refusedHere(form: Form): Record<string, string> {
  const refused: Record<string, string> = {}
  if (minutes(form.grace) === null) refused['graceMinutes'] = t('minutesRange')
  if (minutes(form.inputLimit) === null) refused['inputLimitMinutes'] = t('minutesRange')
  const seen = new Set<string>()
  for (const row of form.names) {
    const reported = row.reported.trim()
    if (reported === '') continue
    if (seen.has(reported)) {
      refused['speakerNames'] = t('duplicateSpeaker', { name: reported })
      break
    }
    seen.add(reported)
  }
  return refused
}

function address(player: PlayerAddress): string {
  return player.port === 11000 ? player.host : `${player.host}:${player.port}`
}

/** `playerSet`: the setup state's word; set without a stored player, it is a fake one. */
export function SettingsPage({
  playerSet,
  onLoggedOut,
}: {
  playerSet: boolean
  onLoggedOut: () => void
}) {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [form, setForm] = useState<Form | null>(null)
  const [changingPlayer, setChangingPlayer] = useState(false)
  // Reasons by field: Jukelight's own (shown as its values), and the
  // app's checks before sending (from the messages).
  const [fields, setFields] = useState<Record<string, string>>({})
  const [checked, setChecked] = useState<Record<string, string>>({})
  const [notice, setNotice] = useState<{ kind: 'error' | 'success'; text: string } | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    api
      .settings()
      .then((loaded) => {
        setSettings(loaded)
        setForm(formOf(loaded))
      })
      .catch((failure: unknown) => setNotice({ kind: 'error', text: errorMessage(failure) }))
  }, [])

  function stored(next: Settings) {
    setSettings(next)
    setForm(formOf(next))
    setFields({})
    setChecked({})
    setNotice({ kind: 'success', text: t('saved') })
  }

  async function save(event: FormEvent) {
    event.preventDefault()
    if (!form) return
    setNotice(null)
    const refused = refusedHere(form)
    setChecked(refused)
    setFields({})
    if (Object.keys(refused).length > 0) return
    setBusy(true)
    try {
      stored(
        await api.saveSettings({
          graceMinutes: Number(form.grace.trim()),
          inputLimitMinutes: Number(form.inputLimit.trim()),
          speakerNames: Object.fromEntries(
            form.names
              .filter((row) => row.reported.trim() !== '' || row.name.trim() !== '')
              .map((row) => [row.reported, row.name]),
          ),
          outputSpeaker: form.outputSpeaker.trim() === '' ? null : form.outputSpeaker,
        }),
      )
    } catch (failure) {
      const fromJukelight = fieldErrors(failure)
      setFields(fromJukelight)
      // Refused fields show their reasons by each field; other failures above.
      if (Object.keys(fromJukelight).length === 0) {
        setNotice({ kind: 'error', text: errorMessage(failure) })
      }
    } finally {
      setBusy(false)
    }
  }

  async function choosePlayer(player: PlayerAddress) {
    try {
      // Only the player changes: unsaved edits of the other settings stay.
      setSettings(await api.saveSettings({ player }))
      setNotice({ kind: 'success', text: t('saved') })
      setChangingPlayer(false)
    } catch (failure) {
      setNotice({ kind: 'error', text: errorMessage(failure) })
    }
  }

  async function logOut() {
    setNotice(null)
    try {
      await api.logout()
    } catch {
      setNotice({ kind: 'error', text: t('logoutFailed') })
      return
    }
    onLoggedOut()
  }

  /** A field's reason: Jukelight's, or the app's own check. */
  const reason = (field: string) =>
    fields[field] ? <Value>{fields[field]}</Value> : (checked[field] ?? null)

  const setRow = (index: number, row: Partial<NameRow>) =>
    form &&
    setForm({
      ...form,
      names: form.names.map((current, i) => (i === index ? { ...current, ...row } : current)),
    })

  return (
    <Page
      title={t('settingsTitle')}
      actions={
        <Button variant="secondary" onClick={() => void logOut()}>
          {t('logOut')}
        </Button>
      }
    >
      {notice && <Notice kind={notice.kind}>{notice.text}</Notice>}
      {settings && form && (
        <>
          <Section title={t('playerSection')}>
            {settings.player ? (
              <p className="mb-4">
                {t('currentPlayer')} <Value>{address(settings.player)}</Value>
              </p>
            ) : (
              <p className="mb-4">{t('noPlayer')}</p>
            )}
            {playerSet && !settings.player && <Notice kind="info">{t('fakePlayer')}</Notice>}
            {changingPlayer ? (
              <>
                <PlayerPicker onChoose={choosePlayer} />
                <Button variant="secondary" onClick={() => setChangingPlayer(false)}>
                  {t('keepPlayer')}
                </Button>
              </>
            ) : (
              <Button variant="secondary" onClick={() => setChangingPlayer(true)}>
                {t('changePlayer')}
              </Button>
            )}
          </Section>

          <MusicAssistantSection />

          <PlugSection />

          <AgentTokenSection />

          {/* Jukelight checks the values, so its reasons show by each field. */}
          <form onSubmit={save} noValidate>
            <Section title={t('screenSection')}>
              <Field
                label={t('grace')}
                hint={t('graceHint')}
                type="number"
                min={0}
                max={1440}
                value={form.grace}
                error={reason('graceMinutes')}
                onChange={(event) => setForm({ ...form, grace: event.target.value })}
              />
              <Field
                label={t('inputLimit')}
                hint={t('inputLimitHint')}
                type="number"
                min={0}
                max={1440}
                value={form.inputLimit}
                error={reason('inputLimitMinutes')}
                onChange={(event) => setForm({ ...form, inputLimit: event.target.value })}
              />
            </Section>

            <Section title={t('speakersSection')}>
              <p className="mb-4 text-sm text-muted">{t('speakerNamesHint')}</p>
              {form.names.length > 0 && (
                <div className="mb-2 grid grid-cols-[1fr_1fr_auto] gap-2 text-sm font-medium">
                  <span>{t('reportedName')}</span>
                  <span>{t('yourName')}</span>
                  <span className="sr-only">{t('removeName')}</span>
                </div>
              )}
              {form.names.map((row, index) => (
                <div key={index} className="mb-2 grid grid-cols-[1fr_1fr_auto] gap-2">
                  <RowInput
                    label={t('reportedName')}
                    value={row.reported}
                    onChange={(event) => setRow(index, { reported: event.target.value })}
                  />
                  <RowInput
                    label={t('yourName')}
                    value={row.name}
                    onChange={(event) => setRow(index, { name: event.target.value })}
                  />
                  <Button
                    variant="secondary"
                    onClick={() => setForm({ ...form, names: form.names.filter((_, i) => i !== index) })}
                  >
                    {t('removeName')}
                  </Button>
                </div>
              ))}
              {reason('speakerNames') && <Notice kind="error">{reason('speakerNames')}</Notice>}
              <div className="mb-6">
                <Button
                  variant="secondary"
                  onClick={() => setForm({ ...form, names: [...form.names, { reported: '', name: '' }] })}
                >
                  {t('addName')}
                </Button>
              </div>
              <Field
                label={t('outputSpeaker')}
                hint={t('outputSpeakerHint')}
                value={form.outputSpeaker}
                error={fields['outputSpeaker'] && <Value>{fields['outputSpeaker']}</Value>}
                onChange={(event) => setForm({ ...form, outputSpeaker: event.target.value })}
              />
            </Section>

            <Button type="submit" disabled={busy}>
              {busy ? t('saving') : t('save')}
            </Button>
          </form>
        </>
      )}
    </Page>
  )
}
