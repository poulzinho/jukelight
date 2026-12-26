import { type FormEvent, useEffect, useState } from 'react'
import { api, type PlayerAddress, type Settings } from '../api.ts'
import { Button, Field, Notice, Page, Section, Value } from '../components/ui.tsx'
import { errorMessage, fieldErrors } from '../errors.ts'
import { t } from '../messages/t.ts'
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

function address(player: PlayerAddress): string {
  return player.port === 11000 ? player.host : `${player.host}:${player.port}`
}

export function SettingsPage({ onLoggedOut }: { onLoggedOut: () => void }) {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [form, setForm] = useState<Form | null>(null)
  const [changingPlayer, setChangingPlayer] = useState(false)
  const [fields, setFields] = useState<Record<string, string>>({})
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
    setNotice({ kind: 'success', text: t('saved') })
  }

  async function save(event: FormEvent) {
    event.preventDefault()
    if (!form) return
    setBusy(true)
    setNotice(null)
    try {
      stored(
        await api.saveSettings({
          graceMinutes: Number(form.grace),
          inputLimitMinutes: Number(form.inputLimit),
          speakerNames: Object.fromEntries(
            form.names
              .filter((row) => row.reported.trim() !== '' || row.name.trim() !== '')
              .map((row) => [row.reported, row.name]),
          ),
          outputSpeaker: form.outputSpeaker.trim() === '' ? null : form.outputSpeaker,
        }),
      )
    } catch (failure) {
      const refused = fieldErrors(failure)
      setFields(refused)
      // Refused fields show their reasons by each field; other failures above.
      if (Object.keys(refused).length === 0) {
        setNotice({ kind: 'error', text: errorMessage(failure) })
      }
    } finally {
      setBusy(false)
    }
  }

  async function choosePlayer(player: PlayerAddress) {
    try {
      stored(await api.saveSettings({ player }))
      setChangingPlayer(false)
    } catch (failure) {
      setNotice({ kind: 'error', text: errorMessage(failure) })
    }
  }

  async function logOut() {
    await api.logout().catch(() => undefined)
    onLoggedOut()
  }

  const setRow = (index: number, row: Partial<NameRow>) =>
    form &&
    setForm({
      ...form,
      names: form.names.map((current, i) => (i === index ? { ...current, ...row } : current)),
    })

  return (
    <Page title={t('settingsTitle')}>
      <div className="mb-6 flex justify-end">
        <Button variant="secondary" onClick={() => void logOut()}>
          {t('logOut')}
        </Button>
      </div>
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
                error={fields['graceMinutes'] && <Value>{fields['graceMinutes']}</Value>}
                onChange={(event) => setForm({ ...form, grace: event.target.value })}
              />
              <Field
                label={t('inputLimit')}
                hint={t('inputLimitHint')}
                type="number"
                min={0}
                max={1440}
                value={form.inputLimit}
                error={fields['inputLimitMinutes'] && <Value>{fields['inputLimitMinutes']}</Value>}
                onChange={(event) => setForm({ ...form, inputLimit: event.target.value })}
              />
            </Section>

            <Section title={t('speakersSection')}>
              <p className="mb-4 text-sm text-muted">{t('speakerNamesHint')}</p>
              {form.names.map((row, index) => (
                <div key={index} className="mb-2 flex items-end gap-2">
                  <div className="flex-1">
                    <Field
                      label={t('reportedName')}
                      value={row.reported}
                      onChange={(event) => setRow(index, { reported: event.target.value })}
                    />
                  </div>
                  <div className="flex-1">
                    <Field
                      label={t('yourName')}
                      value={row.name}
                      onChange={(event) => setRow(index, { name: event.target.value })}
                    />
                  </div>
                  <div className="mb-4">
                    <Button
                      variant="secondary"
                      onClick={() =>
                        setForm({ ...form, names: form.names.filter((_, i) => i !== index) })
                      }
                    >
                      {t('removeName')}
                    </Button>
                  </div>
                </div>
              ))}
              {fields['speakerNames'] && (
                <Notice kind="error">
                  <Value>{fields['speakerNames']}</Value>
                </Notice>
              )}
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
