Music Assistant 2.10.6's answers to logging in, creating a token, `/info` and
`providers`, recorded on the reference setup (2026-12-31, task 2.1 of DEV-67)
and scrubbed: tokens, ids, names and addresses are example values. The HTTP
status of each answer:

| File | Request | Status |
|---|---|---|
| `info.json` | `GET /info` (no token needed) | 200 |
| `login-accepted.json` | `POST /auth/login` with `{"credentials": {"username", "password"}}` | 200 |
| `login-refused.json` | the same, with a wrong password | 401 |
| `token-create.json` | `POST /api` `{"command": "auth/token/create", "args": {"name"}}`, with the session token | 200 |
| `providers.json` | `POST /api` `{"command": "providers"}`, with a long-lived token (trimmed to one provider) | 200 |
| `unauthorized.txt` | `POST /api` with a wrong token (a plain text body) | 401 |
