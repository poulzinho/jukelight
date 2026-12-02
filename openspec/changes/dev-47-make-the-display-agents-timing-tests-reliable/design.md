## Context

`crates/app/tests/display_agent.rs` runs the real agent script
(`host/display-agent/jukelight-display-agent`) with `sh`, against a local
test backend, with a fake `swaymsg` and power commands that record their
calls in a file. It uses short settings (retry 1 s, silence 2 s, fail-safe
2 s), so most scenarios take a few seconds. Waits are either
`wait_for(expected, limit)`, which polls every 50 ms until the recorded
calls equal `expected`, or a fixed `sleep` followed by an assertion. The
common limit `SOON` is 3 seconds.

Under the load of the whole workspace's tests, every process start (the
script, `curl`, `date`, the fakes) takes longer, on macOS especially. The
agent's actions then come later, never earlier.

Tests: this change touches only the HTTP-level integration tests of the
display agent; no domain, adapter, contract or kiosk tests change.

## Goals / Non-Goals

**Goals:**
- Every display agent test passes under load, and still fails when the
  behaviour its scenario describes is broken.
- 20 runs in a row of the whole workspace's tests pass locally.

**Non-Goals:**
- Changing the agent or the spec.
- Speeding the tests up.

## Decisions

### 1. One generous limit for things that must happen

A single `PATIENCE` limit of 10 seconds replaces `SOON` (3 s) and the
tight limits written in place (1, 2 and 4 s) wherever a test waits for
something that must happen. `wait_for` returns as soon as it happens, so
only a failing run takes longer.

Alternatives: scale every limit by a factor from an environment variable
(more to explain, and CI would need it set); retry the flaky tests (hides
real failures). 10 s is about three times the slowest expected wait.

### 2. Wait for a state, not an exact moment

A new helper, `wait_until(limit, what, condition)`, polls until a
condition on the recorded calls holds. `reconnect_with_the_same_decision`
waits until at least two calls were recorded and all of them are
`output * power off`: the scenario is "runs off again", and further
reconnections are allowed.

Alternative: change the agent to measure the connection in milliseconds,
so it always waits after a short connection. That is a behaviour change
for a test's sake, and `date +%s%N` is not portable to macOS's `date`.

### 3. Measure the spec's timings from the agent's actions

Where a scenario states a timing, the test measures it from something the
agent did, and keeps the check that load cannot break:

- *Plug keeps refusing* (waits of 1 s, then 2 s, then 4 s): wait for the
  third attempt, then check that no fourth comes within the next 3 s. A
  fixed 1 s retry would make the fourth come after 1 s, so the backoff is
  still tested.
- *Plug unreachable for a while*: wait for the third attempt with
  `PATIENCE`, then check that no more come and the agent keeps running,
  as before.
- *Backend unreachable* (fail-safe 2 s), with and without a power-off
  command: check that nothing was switched after 1 s (too early is a
  failure, and load can't make it early), then wait for the off switch
  with `PATIENCE`, then check it stays at one.
- *Silent connection* (silence limit 2 s): wait until the backend has seen
  a second connection, then check that each connection applied its first
  decision.
- *Backend restarts*: the scenario's "within 2 seconds of the restart"
  stays as it is: it is measured from the restart, and it has not failed.
  If the 20 runs show it failing, it gets the same treatment.

Negative checks after a fixed sleep (no extra switch from heartbeats, at
most two silence checks in 5 s, no power-on retry after the decision off)
stay: load makes the agent do less in that time, not more.

## Risks / Trade-offs

- [A broken agent makes a test fail after 10 s instead of 3 s] → Only
  failing runs are slower; acceptable.
- [Load could still exceed 10 s] → Not seen; the 20 runs show the margin.
- [Removing the fail-safe's upper bound ("by 3 s")] → Replaced by a lower
  bound (not before 1 s), which catches a fail-safe that fires at once;
  the 2 s period itself is set by the agent's comparison, which the
  scenario still exercises.
