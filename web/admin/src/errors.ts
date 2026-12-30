import { ApiError, type FieldError } from './api.ts'
import { isMessageKey, t } from './messages/t.ts'

/** The message for a failed request. */
export function errorMessage(error: unknown): string {
  const reason = error instanceof ApiError ? `error.${error.reason}` : 'error.unknown'
  return isMessageKey(reason) ? t(reason) : t('error.unknown')
}

/** The refused fields of a failed request, by field. */
export function fieldErrors(error: unknown): Record<string, string> {
  if (!(error instanceof ApiError)) return {}
  return Object.fromEntries(error.fields.map((field: FieldError) => [field.field, field.message]))
}
