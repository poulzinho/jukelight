/**
 * Spec: administration, "Settings page" (the smart plug and display agent
 * sections), against a fake backend.
 */
import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { PlugStatus } from './api.ts'
import App from './App.tsx'
import { fakeBackend } from './test/backend.ts'

afterEach(() => {
  vi.unstubAllGlobals()
})

const user = () => userEvent.setup()

function settingsWith(plug: PlugStatus = { kind: null, address: null, password: 'not-set' }) {
  const backend = fakeBackend({ admin: true, loggedIn: true, plug })
  backend.settings.player = { host: '192.168.1.40', port: 11000 }
  render(<App />)
  return backend
}

/** A section by its heading, once it has loaded (its buttons show then). */
async function section(name: string) {
  const heading = await screen.findByRole('heading', { name })
  const found = within(heading.closest('section')!)
  await found.findAllByRole('button')
  return found
}

describe('the smart plug section', () => {
  it('test the plug: a Shelly Gen 3 with its authentication on', async () => {
    settingsWith()
    const plug = await section('Smart plug')
    expect(plug.getByText('No plug is set.')).toBeInTheDocument()
    await user().type(plug.getByLabelText('Plug address'), '192.168.1.60')
    await user().click(plug.getByRole('button', { name: 'Test' }))
    expect(await plug.findByText('A Shelly of generation 3 answers (model S3PL-30110EU).')).toBeInTheDocument()
    expect(plug.getByText('Its authentication is on: set its password here.')).toBeInTheDocument()
  })

  it('each failed test is said with the address', async () => {
    settingsWith()
    const plug = await section('Smart plug')
    const address = plug.getByLabelText('Plug address')
    for (const [typed, said] of [
      ['192.168.1.99', 'Nothing answers at 192.168.1.99.'],
      ['192.168.1.62', "192.168.1.62 answers, but it isn't a Shelly."],
      ['192.168.1.61', 'A Shelly of generation 1 answers at 192.168.1.61. Jukelight needs generation 2 or later.'],
    ] as const) {
      await user().clear(address)
      await user().type(address, typed)
      await user().click(plug.getByRole('button', { name: 'Test' }))
      expect(await plug.findByText(said)).toBeInTheDocument()
    }
  })

  it('save the plug with its password: the field empties and the password is set', async () => {
    const backend = settingsWith()
    const plug = await section('Smart plug')
    await user().type(plug.getByLabelText('Plug address'), '192.168.1.60')
    await user().type(plug.getByLabelText('Plug password'), 'example-plug-password')
    await user().click(plug.getByRole('button', { name: 'Save the plug' }))
    expect(await plug.findByText('Password set')).toBeInTheDocument()
    expect(plug.getByLabelText('Plug password')).toHaveValue('')
    expect(plug.getByText('192.168.1.60')).toBeInTheDocument()
    expect(backend.plugStores).toEqual([
      { kind: 'shelly', address: '192.168.1.60', password: 'example-plug-password' },
    ])
  })

  it('password left unchanged: only the address is sent, and the password stays set', async () => {
    const backend = settingsWith({ kind: 'shelly', address: '192.168.1.60', password: 'set' })
    const plug = await section('Smart plug')
    expect(plug.getByText('Password set')).toBeInTheDocument()
    const address = plug.getByLabelText('Plug address')
    expect(address).toHaveValue('192.168.1.60')
    await user().clear(address)
    await user().type(address, '192.168.1.61')
    await user().click(plug.getByRole('button', { name: 'Save the plug' }))
    expect(await plug.findByText('Plug saved.')).toBeInTheDocument()
    expect(plug.getByLabelText('Plug password')).toHaveValue('')
    expect(plug.getByText('Password set')).toBeInTheDocument()
    expect(backend.plugStores).toEqual([{ kind: 'shelly', address: '192.168.1.61' }])
  })

  it('an invalid address: the reason by the field', async () => {
    settingsWith()
    const plug = await section('Smart plug')
    await user().type(plug.getByLabelText('Plug address'), '192.168.1.60:80')
    await user().click(plug.getByRole('button', { name: 'Save the plug' }))
    expect(
      await plug.findByText('a host name or IP address, without a port, http:// or a path'),
    ).toBeInTheDocument()
  })

  it('remove the plug', async () => {
    const backend = settingsWith({ kind: 'shelly', address: '192.168.1.60', password: 'set' })
    const plug = await section('Smart plug')
    await user().click(plug.getByRole('button', { name: 'Remove the plug' }))
    expect(await plug.findByText('No plug is set.')).toBeInTheDocument()
    expect(backend.plug).toEqual({ kind: null, address: null, password: 'not-set' })
  })

  it("an unreadable password asks for it again", async () => {
    settingsWith({ kind: 'shelly', address: '192.168.1.60', password: 'unreadable' })
    const plug = await section('Smart plug')
    expect(plug.getByText("The password can't be read. Type it again.")).toBeInTheDocument()
  })
})

describe('the display agent section', () => {
  it('the agent token shows once, with where to put it, and not after a reload', async () => {
    const backend = settingsWith()
    const agent = await section('Display agent')
    expect(agent.getByText('No agent token yet.')).toBeInTheDocument()
    await user().click(agent.getByRole('button', { name: 'Create a token' }))
    const token = backend.agentTokens[0]!
    expect(await agent.findByDisplayValue(`JUKELIGHT_AGENT_TOKEN=${token}`)).toBeInTheDocument()
    expect(agent.getByText(/Copy this line into ~\/.config\/jukelight\/display-agent.env/)).toBeInTheDocument()

    // A reload: the token is gone from the page.
    document.body.innerHTML = ''
    render(<App />)
    const again = await section('Display agent')
    expect(again.getByText(/An agent token exists, created/)).toBeInTheDocument()
    expect(again.queryByDisplayValue(new RegExp(token))).not.toBeInTheDocument()
    expect(again.getByRole('button', { name: 'Create a new token' })).toBeInTheDocument()
  })

  it('a new token replaces the old one, and says so', async () => {
    const backend = settingsWith()
    backend.agentToken = { exists: true, createdAt: 1_767_225_600_000 }
    const agent = await section('Display agent')
    expect(agent.getByText('A new token replaces the old one: update the host too.')).toBeInTheDocument()
    await user().click(agent.getByRole('button', { name: 'Create a new token' }))
    expect(await agent.findByDisplayValue(`JUKELIGHT_AGENT_TOKEN=${backend.agentTokens[0]}`)).toBeInTheDocument()
  })
})
