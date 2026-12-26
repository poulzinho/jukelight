import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode } from 'react'
import { useId } from 'react'

/** A value from Jukelight or the network, shown as it is, not a message. */
export function Value({ children }: { children: ReactNode }) {
  return <span data-value="">{children}</span>
}

export function Page({
  title,
  step,
  actions,
  children,
}: {
  title: string
  step?: string
  /** Shown beside the title, for example "Log out". */
  actions?: ReactNode
  children: ReactNode
}) {
  return (
    <main className="mx-auto max-w-xl px-6 py-12">
      {step && <p className="mb-2 text-sm text-muted">{step}</p>}
      <div className="mb-6 flex items-center justify-between gap-4">
        <h1 className="text-3xl font-semibold">{title}</h1>
        {actions}
      </div>
      {children}
    </main>
  )
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mb-8 rounded-2xl border border-line bg-panel p-6">
      <h2 className="mb-4 text-xl font-semibold">{title}</h2>
      {children}
    </section>
  )
}

type FieldProps = InputHTMLAttributes<HTMLInputElement> & {
  label: string
  hint?: string
  error?: ReactNode | undefined
}

/** A labelled input with its hint and, when refused, the reason. */
export function Field({ label, hint, error, ...input }: FieldProps) {
  const id = useId()
  return (
    <div className="mb-4">
      <label htmlFor={id} className="mb-1 block font-medium">
        {label}
      </label>
      <input
        id={id}
        aria-invalid={error ? true : undefined}
        aria-describedby={`${id}-hint ${id}-error`}
        className="w-full rounded-lg border border-line bg-page px-3 py-2 text-white focus:border-accent focus:outline-none aria-invalid:border-danger"
        {...input}
      />
      {hint && (
        <p id={`${id}-hint`} className="mt-1 text-sm text-muted">
          {hint}
        </p>
      )}
      {error && (
        <p id={`${id}-error`} role="alert" className="mt-1 text-sm text-danger">
          {error}
        </p>
      )}
    </div>
  )
}

/** An input labelled for screen readers only, for rows under headings. */
export function RowInput({ label, ...input }: InputHTMLAttributes<HTMLInputElement> & { label: string }) {
  return (
    <input
      aria-label={label}
      className="w-full min-w-0 rounded-lg border border-line bg-page px-3 py-2 text-white focus:border-accent focus:outline-none"
      {...input}
    />
  )
}

export function Button({
  variant = 'primary',
  ...button
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: 'primary' | 'secondary' }) {
  const look =
    variant === 'primary'
      ? 'bg-accent text-page hover:brightness-110'
      : 'border border-line text-white hover:border-accent'
  return (
    <button
      type="button"
      className={`rounded-lg px-4 py-2 font-medium disabled:opacity-50 ${look}`}
      {...button}
    />
  )
}

export function Notice({ kind, children }: { kind: 'error' | 'success' | 'info'; children: ReactNode }) {
  const colour = { error: 'text-danger', success: 'text-success', info: 'text-muted' }[kind]
  return (
    <p role={kind === 'error' ? 'alert' : 'status'} className={`mb-4 ${colour}`}>
      {children}
    </p>
  )
}
