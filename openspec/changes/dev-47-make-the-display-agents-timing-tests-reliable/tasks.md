## 1. Reliable display agent tests (one pull request, DEV-47)

- [x] 1.1 Baseline: run the whole workspace's tests 20 times on `main` and record which display agent tests fail (done: 6 runs before stopping, 3 failed, all in `plug_unreachable_for_a_while`: two of three attempts within 4 s)
- [x] 1.2 Add `PATIENCE` (10 s) and `wait_until`; use `PATIENCE` for every wait on something that must happen (decisions 1 and 2)
- [x] 1.3 `reconnect_with_the_same_decision`: wait until at least two off switches, all off (decision 2)
- [x] 1.4 Power command retries: *plug unreachable for a while* and *plug keeps refusing* measured from the third attempt (decision 3)
- [x] 1.5 Fail-safe tests: nothing switched after 1 s, then the off switch, once (decision 3)
- [x] 1.6 `silent_connection`: wait for the second connection (decision 3)
- [x] 1.7 Check each changed test still fails when its behaviour is broken (for example a fixed 1 s retry, a fail-safe of 0 s), then restore the agent (done: a fixed 1 s retry, a fail-safe at once (both fail-safe tests), keeping the last decision across connections, no silence limit and no power retry each fail their test)
- [x] 1.8 cargo fmt, clippy `-D warnings`; the whole workspace's tests pass 20 runs in a row locally (done: 20 of 20 runs pass)
- [x] 1.11 CI: cargo-deny reports `pin-project-lite` 0.2.17 as yanked; update it in `Cargo.lock`
- [x] 1.12 CodeRabbit: *plug keeps refusing* measures the waits between attempts from times the power command records, not from when the test wakes up (decision 4)
- [x] 1.13 CodeRabbit: `silent_connection` accepts further connections that each apply on (decision 2)
- [x] 1.14 CodeRabbit: the fail-safe tests compare the off switch's recorded time with the agent's start, not the test's wake-up (decision 4)
- [x] 1.16 The fakes write the time before the call, so a test that sees the call can read its time (the 20 runs found "index out of bounds" twice) (decision 4)
- [x] 1.17 Tests that don't test the silence limit use 30 s, so a stalled run can't make the agent reconnect and switch again (the 20 runs found an extra "on" twice) (decision 5)
- [x] 1.18 Each agent starts in an empty directory, so a directory left by a killed run can't add old times; the connection check reports the calls and times it saw
- [x] 1.15 Repeat 1.7 and 1.8 with these changes (with `caffeinate`, so the Mac doesn't sleep during the runs) (done: the five broken agents still fail their tests; 20 of 20 runs pass with `caffeinate -dims`, 2026-12-03. Earlier loops failed only around the Mac sleeping: after 16 minutes asleep the agent's 600 s fail-safe switches off, correctly)
- [ ] 1.9 Open the pull request; every CI job passes
- [ ] 1.10 Verify: CodeRabbit's review handled
