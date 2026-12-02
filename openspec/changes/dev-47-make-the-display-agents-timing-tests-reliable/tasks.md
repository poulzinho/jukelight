## 1. Reliable display agent tests (one pull request, DEV-47)

- [x] 1.1 Baseline: run the whole workspace's tests 20 times on `main` and record which display agent tests fail (done: 6 runs before stopping, 3 failed, all in `plug_unreachable_for_a_while`: two of three attempts within 4 s)
- [x] 1.2 Add `PATIENCE` (10 s) and `wait_until`; use `PATIENCE` for every wait on something that must happen (decisions 1 and 2)
- [x] 1.3 `reconnect_with_the_same_decision`: wait until at least two off switches, all off (decision 2)
- [x] 1.4 Power command retries: *plug unreachable for a while* and *plug keeps refusing* measured from the third attempt (decision 3)
- [x] 1.5 Fail-safe tests: nothing switched after 1 s, then the off switch, once (decision 3)
- [x] 1.6 `silent_connection`: wait for the second connection (decision 3)
- [x] 1.7 Check each changed test still fails when its behaviour is broken (for example a fixed 1 s retry, a fail-safe of 0 s), then restore the agent (done: a fixed 1 s retry, a fail-safe at once (both fail-safe tests), keeping the last decision across connections, no silence limit and no power retry each fail their test)
- [x] 1.8 cargo fmt, clippy `-D warnings`; the whole workspace's tests pass 20 runs in a row locally (done: 20 of 20 runs pass)
- [ ] 1.9 Open the pull request; every CI job passes
- [ ] 1.10 Verify: CodeRabbit's review handled
