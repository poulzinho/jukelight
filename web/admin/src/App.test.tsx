/**
 * Spec: administration, "First wizard", "Settings page" and the login,
 * against a fake backend.
 */
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import App from './App.tsx'
import { defaultSettings, fakeBackend } from './test/backend.ts'

afterEach(() => {
  vi.unstubAllGlobals()
})

const user = () => userEvent.setup()

describe('first wizard', () => {
  it('fresh install: the admin form, with the setup code field', async () => {
    fakeBackend({ code: undefined })
    render(<App />)
    expect(await screen.findByRole('heading', { name: 'Create the admin' })).toBeInTheDocument()
    expect(screen.getByText('Step 1 of 2')).toBeInTheDocument()
    expect(screen.getByLabelText('Setup code')).toBeInTheDocument()
  })

  it("on Jukelight's own machine, the code is filled in", async () => {
    const backend = fakeBackend({ code: 'ABCD2345' })
    render(<App />)
    await screen.findByRole('heading', { name: 'Create the admin' })
    expect(screen.queryByLabelText('Setup code')).not.toBeInTheDocument()
    await user().type(screen.getByLabelText('Password'), 'example-password')
    await user().click(screen.getByRole('button', { name: 'Create the admin' }))
    await screen.findByRole('heading', { name: 'Choose your player' })
    expect(backend.admin).toBe(true)
  })

  it('a wrong code is said so', async () => {
    const backend = fakeBackend({ code: undefined })
    render(<App />)
    await screen.findByRole('heading', { name: 'Create the admin' })
    // The backend wants a code this browser wasn't given.
    backend.code = 'ABCD2345'
    await user().type(screen.getByLabelText('Password'), 'example-password')
    await user().type(screen.getByLabelText('Setup code'), 'wrongcde')
    await user().click(screen.getByRole('button', { name: 'Create the admin' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('The setup code is wrong')
  })

  it('players found: both listed; choosing one tests it, then saves it', async () => {
    const backend = fakeBackend({ admin: true, loggedIn: true })
    render(<App />)
    await screen.findByRole('heading', { name: 'Choose your player' })
    expect(screen.getByText('Step 2 of 2')).toBeInTheDocument()
    await user().click(await screen.findByRole('button', { name: /Example Player\s*192\.168\.1\.40/ }))
    expect(await screen.findByText('This player answers:')).toBeInTheDocument()
    expect(screen.getByText('Example Model')).toBeInTheDocument()
    await user().click(screen.getByRole('button', { name: 'Use this player' }))
    expect(await screen.findByRole('heading', { name: 'Jukelight is set up' })).toBeInTheDocument()
    expect(backend.settings.player).toEqual({ host: '192.168.1.40', port: 11000 })
    await user().click(screen.getByRole('button', { name: 'Open the settings' }))
    expect(await screen.findByRole('heading', { name: 'Settings' })).toBeInTheDocument()
  })

  it('no player found: it says so and offers typing an address', async () => {
    fakeBackend({ admin: true, loggedIn: true, players: [] })
    render(<App />)
    expect(
      await screen.findByText('No player found on the network. Type its address instead.'),
    ).toBeInTheDocument()
    expect(screen.getByLabelText('Address')).toBeInTheDocument()
  })

  it("test fails: nothing answers, and it isn't saved", async () => {
    const backend = fakeBackend({ admin: true, loggedIn: true, players: [] })
    render(<App />)
    await user().type(await screen.findByLabelText('Address'), '192.168.1.99')
    await user().click(screen.getByRole('button', { name: 'Test' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('No player answers at 192.168.1.99.')
    expect(screen.queryByRole('button', { name: 'Use this player' })).not.toBeInTheDocument()
    expect(backend.saved).toEqual([])
  })

  it('a typed address that answers can be used', async () => {
    const backend = fakeBackend({ admin: true, loggedIn: true, players: [] })
    render(<App />)
    await user().type(await screen.findByLabelText('Address'), '192.168.1.41')
    await user().click(screen.getByRole('button', { name: 'Test' }))
    await user().click(await screen.findByRole('button', { name: 'Use this player' }))
    await screen.findByRole('heading', { name: 'Jukelight is set up' })
    expect(backend.settings.player?.host).toBe('192.168.1.41')
  })
})

describe('login', () => {
  it('an existing admin logs in, then sees the settings', async () => {
    fakeBackend({
      admin: true,
      settings: { ...defaultSettings(), player: { host: '192.168.1.40', port: 11000 } },
    })
    render(<App />)
    await user().type(await screen.findByLabelText('Username'), 'admin')
    await user().type(screen.getByLabelText('Password'), 'example-password')
    await user().click(screen.getByRole('button', { name: 'Log in' }))
    expect(await screen.findByRole('heading', { name: 'Settings' })).toBeInTheDocument()
  })

  it('a wrong password is said so', async () => {
    fakeBackend({ admin: true })
    render(<App />)
    await user().type(await screen.findByLabelText('Username'), 'admin')
    await user().type(screen.getByLabelText('Password'), 'wrong-password')
    await user().click(screen.getByRole('button', { name: 'Log in' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Wrong username or password.')
  })
})

describe('settings page', () => {
  async function settingsPage() {
    const backend = fakeBackend({
      admin: true,
      loggedIn: true,
      settings: { ...defaultSettings(), player: { host: '192.168.1.40', port: 11000 } },
    })
    render(<App />)
    // The heading shows at once; the settings once they have loaded.
    await screen.findByLabelText('Grace period')
    return backend
  }

  it('change the grace period', async () => {
    const backend = await settingsPage()
    const grace = await screen.findByLabelText('Grace period')
    await user().clear(grace)
    await user().type(grace, '5')
    await user().click(screen.getByRole('button', { name: 'Save' }))
    expect(await screen.findByRole('status')).toHaveTextContent('Saved.')
    expect(backend.settings.graceMinutes).toBe(5)
    expect(screen.getByLabelText('Grace period')).toHaveValue(5)
  })

  it('refused value: the reason next to the field, nothing saved', async () => {
    const backend = await settingsPage()
    const grace = await screen.findByLabelText('Grace period')
    await user().clear(grace)
    await user().type(grace, '2000')
    await user().click(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() =>
      expect(screen.getByLabelText('Grace period')).toHaveAttribute('aria-invalid', 'true'),
    )
    expect(screen.getByText('expected whole minutes from 0 to 1440')).toBeInTheDocument()
    expect(screen.queryByText(/Something went wrong/)).not.toBeInTheDocument()
    expect(backend.saved).toEqual([])
  })

  it('speaker names and the output speaker', async () => {
    const backend = await settingsPage()
    await user().click(await screen.findByRole('button', { name: 'Add a speaker' }))
    await user().type(screen.getByLabelText('Name Music Assistant shows'), 'Example Portable Speaker')
    await user().type(screen.getByLabelText('Your name'), 'Kitchen')
    await user().type(screen.getByLabelText("Speaker on the player's output"), 'Example Speaker')
    await user().click(screen.getByRole('button', { name: 'Save' }))
    await screen.findByRole('status')
    expect(backend.settings.speakerNames).toEqual({ 'Example Portable Speaker': 'Kitchen' })
    expect(backend.settings.outputSpeaker).toBe('Example Speaker')
  })

  it('changing the player offers the same list and test', async () => {
    const backend = await settingsPage()
    expect(screen.getByText('192.168.1.40')).toBeInTheDocument()
    await user().click(screen.getByRole('button', { name: 'Change the player' }))
    await user().click(await screen.findByRole('button', { name: /Example Kitchen Player/ }))
    await user().click(await screen.findByRole('button', { name: 'Use this player' }))
    await screen.findByRole('status')
    expect(backend.settings.player?.host).toBe('192.168.1.41')
  })

  it('log out', async () => {
    const backend = await settingsPage()
    await user().click(screen.getByRole('button', { name: 'Log out' }))
    expect(await screen.findByRole('heading', { name: 'Log in' })).toBeInTheDocument()
    expect(backend.loggedIn).toBe(false)
  })
})
