import { Kiosk } from './Kiosk'
import { usePlayer } from './usePlayer'
import { useSetup } from './useSetup'

export default function App() {
  const { player, connection, clockOffsetMs } = usePlayer()
  const setup = useSetup()
  return (
    <Kiosk player={player} connection={connection} clockOffsetMs={clockOffsetMs} setup={setup} />
  )
}
