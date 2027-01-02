/**
 * Spec: administration, "Admin app text" ("No text in components"). Every
 * view is rendered with a pseudo-locale that marks each message; any text
 * shown without the mark, other than a value from Jukelight, came from a
 * component instead of the message file.
 */
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import App from '../App.tsx'
import { defaultSettings, fakeBackend } from '../test/backend.ts'
import { en, type Messages } from './en.ts'
import { useMessages } from './t.ts'

const pseudo = Object.fromEntries(
  Object.entries(en).map(([key, text]) => [key, `⟦${text}⟧`]),
) as Messages

beforeAll(() => useMessages(pseudo))
afterAll(() => useMessages(en))
afterEach(() => vi.unstubAllGlobals())

/** Texts on the page that are neither a marked message nor a value. */
function unmarkedTexts(): string[] {
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
  const unmarked: string[] = []
  let message = ''
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent ?? ''
    if (text.trim() === '' || node.parentElement?.closest('[data-value]')) continue
    // A message may be split around a value; join the pieces.
    message += text
    const opens = (message.match(/⟦/g) ?? []).length
    const closes = (message.match(/⟧/g) ?? []).length
    if (opens === closes) {
      if (message.replace(/⟦[^⟧]*⟧/g, '').trim() !== '') unmarked.push(message)
      message = ''
    }
  }
  if (message.trim() !== '') unmarked.push(message)
  const labels = [...document.querySelectorAll('[aria-label], input[placeholder]')]
    .map((element) => element.getAttribute('aria-label') ?? element.getAttribute('placeholder') ?? '')
    .filter((label) => !/^⟦.*⟧$/.test(label))
  return [...unmarked, ...labels]
}

const user = () => userEvent.setup()

describe('no text in components', () => {
  it('create the admin', async () => {
    fakeBackend({ code: undefined })
    render(<App />)
    await screen.findByRole('heading')
    expect(unmarkedTexts()).toEqual([])
  })

  it('create the admin, with the code filled in, and a refusal', async () => {
    const backend = fakeBackend({ code: 'ABCD2345' })
    render(<App />)
    await screen.findByRole('heading')
    backend.code = 'OTHERCDE'
    await user().type(screen.getByLabelText('⟦Password⟧'), 'example-password')
    await user().click(screen.getByRole('button'))
    await screen.findByRole('alert')
    expect(unmarkedTexts()).toEqual([])
  })

  it('log in', async () => {
    fakeBackend({ admin: true })
    render(<App />)
    await screen.findByRole('heading')
    expect(unmarkedTexts()).toEqual([])
  })

  it('choose the player, players found and one tested', async () => {
    fakeBackend({ admin: true, loggedIn: true })
    render(<App />)
    await user().click(await screen.findByRole('button', { name: /Example Player/ }))
    await screen.findByText('⟦This player answers:⟧')
    expect(unmarkedTexts()).toEqual([])
  })

  // Found in review (#67): the "Done" view, too.
  it('done', async () => {
    fakeBackend({ admin: true, loggedIn: true })
    render(<App />)
    await user().click(await screen.findByRole('button', { name: /Example Player/ }))
    await user().click(await screen.findByRole('button', { name: '⟦Use this player⟧' }))
    await user().click(await screen.findByRole('button', { name: '⟦Skip⟧' }))
    await screen.findByRole('heading', { name: '⟦Jukelight is set up⟧' })
    expect(unmarkedTexts()).toEqual([])
  })

  it('a failed load and a failed search', async () => {
    fakeBackend({ failing: ['GET /api/v1/setup'] })
    const { unmount } = render(<App />)
    await screen.findByRole('button', { name: '⟦Try again⟧' })
    expect(unmarkedTexts()).toEqual([])
    unmount()
    fakeBackend({ admin: true, loggedIn: true, failing: ['GET /api/v1/admin/players'] })
    render(<App />)
    await screen.findByRole('alert')
    expect(unmarkedTexts()).toEqual([])
  })

  it('choose the player, none found and a failed test', async () => {
    fakeBackend({ admin: true, loggedIn: true, players: [] })
    render(<App />)
    await user().type(await screen.findByLabelText('⟦Address⟧'), '192.168.1.99')
    await user().click(screen.getByRole('button', { name: '⟦Test⟧' }))
    await screen.findByRole('alert')
    expect(unmarkedTexts()).toEqual([])
  })

  it('settings, with speaker names and a refused value', async () => {
    fakeBackend({
      admin: true,
      loggedIn: true,
      settings: {
        ...defaultSettings(),
        player: { host: '192.168.1.40', port: 11000 },
        speakerNames: { 'Example Portable Speaker': 'Kitchen' },
        outputSpeaker: 'Example Speaker',
      },
    })
    render(<App />)
    const grace = await screen.findByLabelText('⟦Grace period⟧')
    await user().clear(grace)
    await user().type(grace, '2000')
    await user().click(screen.getByRole('button', { name: '⟦Save⟧' }))
    await screen.findByText('⟦expected whole minutes from 0 to 1440⟧')
    await user().click(screen.getByRole('button', { name: '⟦Change the player⟧' }))
    await screen.findByRole('button', { name: /Example Kitchen Player/ })
    expect(unmarkedTexts()).toEqual([])
  })

  it('the Music Assistant step, with a server found', async () => {
    fakeBackend({ admin: true, loggedIn: true })
    render(<App />)
    await user().click(await screen.findByRole('button', { name: /Example Player/ }))
    await user().click(await screen.findByRole('button', { name: '⟦Use this player⟧' }))
    await screen.findByRole('button', { name: /192\.168\.1\.50/ })
    expect(unmarkedTexts()).toEqual([])
  })

  it('the Music Assistant section: connected, then a refused login', async () => {
    const backend = fakeBackend({
      admin: true,
      loggedIn: true,
      musicAssistant: { address: 'http://192.168.1.50:8095', token: 'set' },
    })
    backend.settings.player = { host: '192.168.1.40', port: 11000 }
    render(<App />)
    await screen.findByText('⟦Token set⟧')
    expect(unmarkedTexts()).toEqual([])

    await user().click(screen.getByRole('button', { name: '⟦Connect again⟧' }))
    await user().type(screen.getByLabelText('⟦Music Assistant address⟧'), 'http://192.168.1.50:8095')
    await user().type(screen.getByLabelText('⟦Music Assistant username⟧'), 'jukelight')
    await user().type(screen.getByLabelText('⟦Music Assistant password⟧'), 'wrong-password')
    await user().click(screen.getByRole('button', { name: '⟦Connect⟧' }))
    await screen.findByText(/Music Assistant refused the username or password/)
    expect(unmarkedTexts()).toEqual([])
  })

  it('the Music Assistant section: an unreadable token', async () => {
    const backend = fakeBackend({
      admin: true,
      loggedIn: true,
      musicAssistant: { address: 'http://192.168.1.50:8095', token: 'unreadable' },
    })
    backend.settings.player = { host: '192.168.1.40', port: 11000 }
    render(<App />)
    await screen.findByText(/The token can't be read/)
    expect(unmarkedTexts()).toEqual([])
  })

  it('the smart plug section, tested, and the display agent section with a new token', async () => {
    const backend = fakeBackend({ admin: true, loggedIn: true })
    backend.settings.player = { host: '192.168.1.40', port: 11000 }
    render(<App />)
    await user().type(await screen.findByLabelText('⟦Plug address⟧'), '192.168.1.60')
    await user().click(screen.getByRole('button', { name: '⟦Test⟧' }))
    await screen.findByText(/A Shelly of generation 3 answers/)
    await user().click(screen.getByRole('button', { name: '⟦Create a token⟧' }))
    await screen.findByText(/Copy this line into/)
    expect(unmarkedTexts()).toEqual([])
  })

  it('the smart plug section with a stored plug and a failed test', async () => {
    const backend = fakeBackend({
      admin: true,
      loggedIn: true,
      plug: { kind: 'shelly', address: '192.168.1.99', password: 'unreadable' },
      agentToken: { exists: true, createdAt: 1_767_225_600_000 },
    })
    backend.settings.player = { host: '192.168.1.40', port: 11000 }
    render(<App />)
    await screen.findByText(/The password can't be read/)
    await user().click(screen.getByRole('button', { name: '⟦Test⟧' }))
    await screen.findByText(/Nothing answers at/)
    expect(unmarkedTexts()).toEqual([])
  })
})
