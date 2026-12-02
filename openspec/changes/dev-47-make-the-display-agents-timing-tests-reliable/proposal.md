# DEV-47: Make the display agent's timing tests reliable

## Why

Some display agent tests fail now and then, and pass when run again.
`plug_unreachable_for_a_while` failed twice in about five local runs of the
whole workspace's tests (12 November 2026) and again on the first run on
2 December. `reconnect_with_the_same_decision` failed in CI on 29 November.
A flaky test hides real failures and costs a CI re-run each time, so the
tests should wait for what the agent does, not for the clock.

The tests run the real agent script as a separate process. When the whole
workspace's tests run in parallel, starting it and its commands takes
longer, so anything the agent does can come later than in a quiet run.
The tests fail in three ways:

- **Tight limits.** A wait gives up shortly after the time the agent
  needs: `plug_unreachable_for_a_while` allows 4 seconds for a third
  attempt that comes after about 3.
- **A short-lived state.** `reconnect_with_the_same_decision` expects
  exactly two "off" switches. The agent keeps reconnecting, and sometimes
  reconnects at once (its "connection lasted the retry interval" check
  counts whole seconds), so the state with two switches can pass before
  the test looks: CI saw four.
- **Sleeps timed from the test's start.** Some tests sleep a fixed time
  and then expect a result, so a slow start leaves too little time.

## What Changes

- The tests in `crates/app/tests/display_agent.rs` that wait for
  something to happen wait up to one generous limit (10 seconds). They
  still go on as soon as it happens, so a passing run takes as long as
  before.
- Tests that check a state the agent moves through wait until it has been
  reached ("at least two off switches"), not for an exact moment.
- Tests that check timing from the spec measure it from the agent's own
  actions (its first attempt, its last switch), not from the test's start.
  A check that something did *not* happen too early stays, because load
  only makes the agent later.

Non-goals:
- No change to the agent script or its behaviour. Its whole-second check
  is harmless with the real retry interval (5 seconds by default), so it
  stays.
- No change to the display-agent spec: every scenario keeps its test.
- Other test files: no flaky test has been seen there.

Roadmap step: none; this is upkeep of the step 3 (display power) tests.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
None: only the tests change. The change sets `skip_specs: true`.

## Impact

- `crates/app/tests/display_agent.rs` only.
- Passing runs take about as long as before; a failing wait reports after
  10 seconds instead of 3 or 4.
