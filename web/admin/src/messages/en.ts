/**
 * Every text the admin app shows, in English. A translation is another
 * object with the same keys; components never hold text of their own.
 * `{name}` marks a value filled in by `t()`.
 */
export const en = {
  appName: 'Jukelight',
  save: 'Save',
  saving: 'Saving…',
  saved: 'Saved.',
  logOut: 'Log out',
  minutes: 'minutes',
  step: 'Step {step} of 2',
  retry: 'Try again',

  createTitle: 'Create the admin',
  createIntro: "This account changes Jukelight's settings. Keep its password somewhere safe.",
  username: 'Username',
  password: 'Password',
  passwordHint: 'At least 10 characters.',
  code: 'Setup code',
  codeHint: "The 8 characters on the kiosk's screen.",
  codeFilledIn: "This browser runs on Jukelight's own machine, so Jukelight filled in the setup code.",
  createButton: 'Create the admin',

  loginTitle: 'Log in',
  loginButton: 'Log in',

  playerTitle: 'Choose your player',
  playerIntro: 'Jukelight shows what this player plays.',
  searching: 'Searching the network for players…',
  playersFound: 'Players on your network',
  noPlayerFound: 'No player found on the network. Type its address instead.',
  searchFailed: "The search for players didn't finish.",
  searchAgain: 'Search again',
  typeAddress: 'Or type its address',
  host: 'Address',
  hostHint: 'An IP address or host name, for example 192.168.1.40.',
  port: 'Port',
  test: 'Test',
  testing: 'Testing…',
  playerAnswers: 'This player answers:',
  model: 'Model:',
  usePlayer: 'Use this player',
  noAnswer: 'No player answers at {host}.',
  notAPlayer: "{host} answers, but it isn't a BluOS player.",

  doneTitle: 'Jukelight is set up',
  doneBody: 'The kiosk now shows what your player plays.',
  toSettings: 'Open the settings',

  settingsTitle: 'Settings',
  playerSection: 'Player',
  currentPlayer: 'Jukelight follows the player at',
  noPlayer: 'No player is set.',
  fakePlayer:
    'Jukelight runs with a fake player (JUKELIGHT_DEVICE). It follows the player set here once that setting is gone.',
  changePlayer: 'Change the player',
  keepPlayer: 'Keep the current player',
  screenSection: 'Screen',
  grace: 'Grace period',
  graceHint: 'How long the screen stays on after playback stops, from 0 to 1440 minutes.',
  inputLimit: 'Audio input limit',
  inputLimitHint:
    'How long an audio input keeps the screen on after its signal starts, from 0 to 1440 minutes.',
  speakersSection: 'Speakers',
  speakerNamesHint: 'Your names for the speakers Music Assistant plays to, by the name it shows.',
  reportedName: 'Name in Music Assistant',
  yourName: 'Your name',
  removeName: 'Remove',
  addName: 'Add a speaker',
  outputSpeaker: "Speaker on the player's output",
  outputSpeakerHint: "The player can't tell which speaker you plugged into its output. Leave it empty for none.",
  minutesRange: 'expected whole minutes from 0 to 1440',
  duplicateSpeaker: '{name} is listed twice. Keep one row for it.',
  logoutFailed: "Jukelight couldn't end the session. Try again.",

  'error.wrong-code': "The setup code is wrong. The kiosk's screen shows the current one.",
  'error.setup-closed': 'Setup is closed. Restart Jukelight to open it again.',
  'error.admin-exists': 'An admin already exists. Log in instead.',
  'error.invalid-username': 'The username needs 1 to 32 characters.',
  'error.short-password': 'The password needs at least 10 characters.',
  'error.wrong-credentials': 'Wrong username or password.',
  'error.too-many-attempts': 'Too many attempts. Try again in a minute.',
  'error.not-logged-in': 'Your session ended. Log in again.',
  'error.storage': "Jukelight couldn't read or store its data.",
  'error.network': "Jukelight doesn't answer. Is it running?",
  'error.unknown': 'Something went wrong. Try again.',
} as const

export type MessageKey = keyof typeof en
export type Messages = Record<MessageKey, string>
