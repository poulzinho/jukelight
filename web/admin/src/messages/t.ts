import { en, type MessageKey, type Messages } from './en.ts'

let current: Messages = en

/** Switches the messages, for a translation or the pseudo-locale test. */
export function useMessages(messages: Messages): void {
  current = messages
}

/** The message for `key`, with each `{name}` replaced by `values[name]`. */
export function t(key: MessageKey, values: Record<string, string | number> = {}): string {
  return current[key].replace(/\{(\w+)\}/g, (match, name: string) =>
    name in values ? String(values[name]) : match,
  )
}

/** `key` as a message key, when it is one (error reasons from the API). */
export function isMessageKey(key: string): key is MessageKey {
  return key in en
}
