// Spec: kiosk-display, "Set me up screen".
import { render, screen } from '@testing-library/react'
import { expect, test } from 'vitest'
import type { Player, Setup } from '../api'
import { Kiosk } from '../Kiosk'
import { player } from '../test/fixtures'

const ADDRESSES = ['http://jukelight.local:8080/admin', 'http://192.168.1.10:8080/admin']

function setup(overrides: Partial<Setup> = {}): Setup {
  return { state: 'needs-admin', player: false, addresses: ADDRESSES, ...overrides }
}

function show(state: Setup | null, snapshot: Player | null = null) {
  return render(<Kiosk player={snapshot} connection="live" clockOffsetMs={0} setup={state} />)
}

test("fresh install on the kiosk's own browser", () => {
  show(setup({ code: 'ABCD2345' }))
  expect(screen.getByRole('heading', { name: 'Set me up' })).toBeInTheDocument()
  expect(screen.getByText('Create the admin')).toBeInTheDocument()
  for (const address of ADDRESSES) expect(screen.getByText(address)).toBeInTheDocument()
  expect(screen.getByTestId('setup-code')).toHaveTextContent('ABCD2345')
  expect(screen.queryByText('nothing playing')).not.toBeInTheDocument()
})

test("another machine's browser: no code", () => {
  show(setup())
  expect(screen.getByRole('heading', { name: 'Set me up' })).toBeInTheDocument()
  expect(screen.getByText(ADDRESSES[0]!)).toBeInTheDocument()
  expect(screen.queryByTestId('setup-code')).not.toBeInTheDocument()
})

test('waiting for the player', () => {
  show(setup({ state: 'needs-player' }))
  expect(screen.getByText('Choose your player')).toBeInTheDocument()
  expect(screen.queryByTestId('setup-code')).not.toBeInTheDocument()
})

test('setup finished: the usual screens', () => {
  show(setup({ state: 'ready', player: true }), player({ state: 'stopped' }))
  expect(screen.queryByRole('heading', { name: 'Set me up' })).not.toBeInTheDocument()
  expect(screen.getByText('nothing playing')).toBeInTheDocument()
  expect(screen.queryByText(/Finish setup at/)).not.toBeInTheDocument()
})

test('upgraded install, playing: no setup text', () => {
  show(setup({ player: true, code: 'ABCD2345' }), player())
  expect(screen.getByRole('heading', { name: 'Example Song' })).toBeInTheDocument()
  expect(screen.queryByText(/Finish setup at/)).not.toBeInTheDocument()
  expect(screen.queryByText('ABCD2345')).not.toBeInTheDocument()
})

test('upgraded install, idle: one line with the first address and the code', () => {
  show(setup({ player: true, code: 'ABCD2345' }), player({ state: 'stopped' }))
  expect(screen.getByText('nothing playing')).toBeInTheDocument()
  const line = screen.getByTestId('finish-setup')
  expect(line).toHaveTextContent(`Finish setup at ${ADDRESSES[0]}`)
  expect(line).toHaveTextContent('ABCD2345')
  expect(line).not.toHaveTextContent(ADDRESSES[1]!)
})

test('upgraded install whose player has not reported yet: still the idle screen', () => {
  show(setup({ player: true }), null)
  expect(screen.queryByRole('heading', { name: 'Set me up' })).not.toBeInTheDocument()
  expect(screen.getByTestId('finish-setup')).toHaveTextContent(`Finish setup at ${ADDRESSES[0]}`)
})

test('no setup state yet: the usual screens', () => {
  show(null, player({ state: 'stopped' }))
  expect(screen.getByText('nothing playing')).toBeInTheDocument()
  expect(screen.queryByTestId('finish-setup')).not.toBeInTheDocument()
})
