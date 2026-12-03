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

### 4. Times recorded by the fakes, not by the test (review of PR #61)

A check that something happened too early or too often, measured by when
the test wakes up, still depends on the test being on time: a late
wake-up can see a correct off switch as "too early", or a correct fourth
retry as "too soon". So the fakes record when they are called, with
`date +%s` next to the call log: the fake `swaymsg` in `switched`, and the
power command in the backoff test in `$ATTEMPTS`.

- *Plug keeps refusing*: wait for the fourth attempt (after about 7 s),
  then check the waits between attempts are at least 1, 2 and 4 seconds.
  Whole seconds are enough: when two moments are at least `n` seconds
  apart, their whole-second times are too. A fixed 1 s retry fails it.
- *Backend unreachable*, both tests: the off switch's time is at least
  2 seconds after the agent's start, which a one-line wrapper records with
  `date +%s` just before it runs the script (a time taken by the test
  before launching it would let a slow launch hide an early switch). The
  agent counts the fail-safe from its own start, in whole seconds, so a
  correct agent always passes; a fail-safe at once fails.

This replaces the checks of decision 3 for these tests ("no fourth within
3 s", "nothing switched after 1 s"). Load only makes the agent later, so
these lower bounds can't fail with a correct agent.

Each fake writes the time before the call: a test reads the times once it
has seen the calls, so they must already be there.

Alternative: millisecond times. macOS's `date` has no `%N`, and whole
seconds are enough for bounds of 1 to 4 seconds.

### 5. A long silence limit where it isn't tested

Every agent ran with a silence limit of 2 s. A stall of the test run longer
than that (seen just after the Mac woke from sleep) makes the agent
reconnect, apply the decision again and add calls the test doesn't
expect. Only *Silent connection* tests that limit, so it keeps 2 s and the
other tests use 30 s.

Alternative: accept repeated calls in every test. That would weaken the
exact checks, such as "heartbeats change nothing".

Negative checks after a fixed sleep (no extra switch from heartbeats, at
most two silence checks in 5 s, no power-on retry after the decision off)
stay: load makes the agent do less in that time, not more.

## Risks / Trade-offs

- [A broken agent makes a test fail after 10 s instead of 3 s] → Only
  failing runs are slower; acceptable.
- [The computer sleeps during a run] → The wall clock jumps; after more
  than 600 s the agent's fail-safe switches off, correctly, and tests that
  count switches fail. Not a test fault: run long test loops with sleep
  prevented (`caffeinate -dims` on macOS).
- [Load could still exceed 10 s] → Not seen; the 20 runs show the margin.
- [Removing the fail-safe's upper bound ("by 3 s")] → Replaced by a lower
  bound (not before 1 s), which catches a fail-safe that fires at once;
  the 2 s period itself is set by the agent's comparison, which the
  scenario still exercises.
