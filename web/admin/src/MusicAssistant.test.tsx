/**
 * Spec: administration, "First wizard" (the Music Assistant step) and
 * "Settings page" (the Music Assistant section), against a fake backend.
 */
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import App from './App.tsx'
import { MA_PASSWORD, MA_TOKEN, fakeBackend } from './test/backend.ts'

afterEach(() => {
  vi.unstubAllGlobals()
})

const user = () => userEvent.setup()
const URL = 'http://192.168.1.50:8095'

/** Logged in, with no player yet: the wizard's player step. */
async function toTheMusicAssistantStep() {
  const backend = fakeBackend({ admin: true, loggedIn: true })
  render(<App />)
  await user().click(await screen.findByRole('button', { name: /Example Player/ }))
  await user().click(await screen.findByRole('button', { name: 'Use this player' }))
  await screen.findByRole('heading', { name: 'Connect Music Assistant' })
  return backend
}

async function logIn(password: string) {
  await user().type(screen.getByLabelText('Music Assistant username'), 'jukelight')
  await user().type(screen.getByLabelText('Music Assistant password'), password)
  await user().click(screen.getByRole('button', { name: 'Connect' }))
}

describe('the wizard', () => {
  it('Music Assistant step: after the player, optional, listing the servers found', async () => {
    await toTheMusicAssistantStep()
    expect(screen.getByText('Step 3 of 3')).toBeInTheDocument()
    expect(await screen.findByRole('button', { name: /Music Assistant.*192\.168\.1\.50/ })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Skip' })).toBeInTheDocument()
  })

  it('Music Assistant skipped: nothing stored, then set up and the settings', async () => {
    const backend = await toTheMusicAssistantStep()
    await user().click(screen.getByRole('button', { name: 'Skip' }))
    expect(await screen.findByRole('heading', { name: 'Jukelight is set up' })).toBeInTheDocument()
    expect(backend.connects).toEqual([])
    await user().click(screen.getByRole('button', { name: 'Open the settings' }))
    expect(await screen.findByText("Music Assistant isn't connected.")).toBeInTheDocument()
  })

  it('done: a found server, a login, then set up', async () => {
    const backend = await toTheMusicAssistantStep()
    await user().click(await screen.findByRole('button', { name: /Music Assistant.*192\.168\.1\.50/ }))
    expect(screen.getByLabelText('Music Assistant address')).toHaveValue(URL)
    await logIn(MA_PASSWORD)
    expect(await screen.findByRole('heading', { name: 'Jukelight is set up' })).toBeInTheDocument()
    expect(backend.connects).toEqual([{ address: URL, username: 'jukelight', password: MA_PASSWORD }])
    expect(backend.musicAssistant).toEqual({ address: URL, token: 'set' })
  })
})

describe('the settings page', () => {
  const settingsWith = (musicAssistant: { address: string | null; token: 'set' | 'not-set' | 'unreadable' }) => {
    const backend = fakeBackend({ admin: true, loggedIn: true, musicAssistant })
    backend.settings.player = { host: '192.168.1.40', port: 11000 }
    render(<App />)
    return backend
  }

  /** The section, once its connection has loaded (its buttons show then). */
  const section = async () => {
    const heading = await screen.findByRole('heading', { name: 'Music Assistant' })
    const music = within(heading.closest('section')!)
    await music.findAllByRole('button')
    return music
  }

  it('not connected: says so and offers connecting', async () => {
    settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    expect(music.getByText("Music Assistant isn't connected.")).toBeInTheDocument()
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    expect(music.getByLabelText('Music Assistant address')).toBeInTheDocument()
  })

  it('connected: the address and "Token set", connect again and disconnect', async () => {
    const backend = settingsWith({ address: URL, token: 'set' })
    const music = await section()
    expect(music.getByText(URL)).toBeInTheDocument()
    expect(music.getByText('Token set')).toBeInTheDocument()
    expect(music.getByRole('button', { name: 'Connect again' })).toBeInTheDocument()
    await user().click(music.getByRole('button', { name: 'Disconnect' }))
    expect(await music.findByText("Music Assistant isn't connected.")).toBeInTheDocument()
    expect(backend.musicAssistant).toEqual({ address: null, token: 'not-set' })
  })

  it('wrong password: said, the password field emptied, nothing changed', async () => {
    const backend = settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), URL)
    await logIn('wrong-password')
    expect(await music.findByText(/Music Assistant refused the username or password/)).toBeInTheDocument()
    expect(music.getByLabelText('Music Assistant password')).toHaveValue('')
    expect(backend.musicAssistant).toEqual({ address: null, token: 'not-set' })
  })

  it('unreadable token: says so and asks to connect again', async () => {
    settingsWith({ address: URL, token: 'unreadable' })
    const music = await section()
    expect(music.getByText(/The token can't be read/)).toBeInTheDocument()
    expect(music.getByRole('button', { name: 'Connect again' })).toBeInTheDocument()
  })

  it('a pasted token: connects, and a refused one empties the field', async () => {
    const backend = settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), URL)
    await user().click(music.getByRole('button', { name: 'Paste a token' }))
    await user().type(music.getByLabelText('Long-lived token'), 'wrong-token')
    await user().click(music.getByRole('button', { name: 'Connect' }))
    expect(await music.findByText('Music Assistant refused the token.')).toBeInTheDocument()
    expect(music.getByLabelText('Long-lived token')).toHaveValue('')

    await user().type(music.getByLabelText('Long-lived token'), MA_TOKEN)
    await user().click(music.getByRole('button', { name: 'Connect' }))
    expect(await music.findByText('Token set')).toBeInTheDocument()
    expect(backend.connects.at(-1)).toEqual({ address: URL, token: MA_TOKEN })
  })

  it('an invalid address: the reason by the field', async () => {
    settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), '192.168.1.50:8095')
    await logIn(MA_PASSWORD)
    expect(await music.findByText('an http:// or https:// address with a host')).toBeInTheDocument()
  })

  it('nothing answers, or something else does: each said with the address', async () => {
    const backend = settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), URL)
    backend.connectFails = () => 'no-answer'
    await logIn(MA_PASSWORD)
    expect(await music.findByText(`Nothing answers at ${URL}.`)).toBeInTheDocument()
    backend.connectFails = () => 'not-music-assistant'
    await logIn(MA_PASSWORD)
    expect(await music.findByText(`${URL} answers, but it isn't Music Assistant.`)).toBeInTheDocument()
  })

  /** A connect that answers only once `answer()` is called. */
  function holdConnects(backend: ReturnType<typeof settingsWith>) {
    let answer = () => {}
    backend.connectGate = new Promise<void>((resolve) => {
      answer = resolve
    })
    return () => answer()
  }

  // Found in review (#72).
  it('an edit during a connect: the section still shows what was stored', async () => {
    const backend = settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    const answer = holdConnects(backend)
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    const address = music.getByLabelText('Music Assistant address')
    await user().type(address, URL)
    await logIn(MA_PASSWORD)
    await user().type(address, '/edited')
    answer()

    expect(await music.findByText(URL)).toBeInTheDocument()
    expect(music.getByText('Token set')).toBeInTheDocument()
    // The form stays, for the edited address; the stale answer closes nothing.
    expect(music.getByLabelText('Music Assistant address')).toHaveValue(`${URL}/edited`)
  })

  // Found in review (#72).
  it("a cancelled form's connect doesn't close the form opened after it", async () => {
    const backend = settingsWith({ address: null, token: 'not-set' })
    const music = await section()
    const answer = holdConnects(backend)
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), URL)
    await logIn(MA_PASSWORD)
    await user().click(music.getByRole('button', { name: 'Cancel' }))
    await user().click(music.getByRole('button', { name: 'Connect Music Assistant' }))
    await user().type(music.getByLabelText('Music Assistant address'), 'http://192.168.1.51:8095')
    answer()

    expect(await music.findByText('Token set')).toBeInTheDocument()
    expect(music.getByLabelText('Music Assistant address')).toHaveValue('http://192.168.1.51:8095')
  })
})
