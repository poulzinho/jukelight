//! Spec: display-agent. Runs the real agent script with `sh` against a local
//! display stream, with short timings and a fake `swaymsg` that records its
//! arguments (design decision 7).

#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::convert::Infallible;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::get;
use futures::{Stream, StreamExt, stream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

const ON: &str = "output * power on";
const OFF: &str = "output * power off";

/// How the test backend behaves on a connection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The decision, its changes and heartbeats.
    Normal,
    /// The decision, then the connection ends.
    CloseAfterFirst,
    /// The decision, then nothing at all, not even heartbeats.
    Silent,
}

/// What the test backend answers the agent's plug settings request.
#[derive(Clone, PartialEq, Eq)]
enum PlugAnswer {
    /// This text, to the right token only.
    Text(String),
    /// 401, as for a replaced token.
    Refused,
    /// 503, as when Jukelight can't answer.
    Down,
    /// Another error status, such as 403 from another address.
    Status(u16),
    /// Status 200, then a body that breaks off.
    CutOff,
}

/// The agent token the test backend accepts.
const AGENT_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Clone)]
struct Backend {
    decision: watch::Sender<&'static str>,
    mode: Mode,
    connections: Arc<AtomicUsize>,
    /// Ends every open stream when set.
    kill: watch::Sender<bool>,
    plug: watch::Sender<PlugAnswer>,
    /// The `Authorization` header of each plug settings request.
    plug_requests: Arc<Mutex<Vec<Option<String>>>>,
}

/// A display stream on a fixed port that can be stopped and started again.
struct TestBackend {
    port: u16,
    backend: Backend,
    server: Option<JoinHandle<()>>,
}

impl TestBackend {
    async fn start(decision: &'static str, mode: Mode) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut test = Self {
            port,
            backend: Backend {
                decision: watch::Sender::new(decision),
                mode,
                connections: Arc::new(AtomicUsize::new(0)),
                kill: watch::Sender::new(false),
                plug: watch::Sender::new(PlugAnswer::Text("none\n".into())),
                plug_requests: Arc::default(),
            },
            server: None,
        };
        test.serve(listener);
        test
    }

    /// A port where nothing answers.
    async fn unreachable() -> Self {
        let mut test = Self::start("on", Mode::Normal).await;
        test.stop();
        test
    }

    fn serve(&mut self, listener: tokio::net::TcpListener) {
        self.backend.kill.send_replace(false);
        let app = Router::new()
            .route("/api/v1/display", get(display))
            .route("/api/v1/agent/plug", get(agent_plug))
            .with_state(self.backend.clone());
        self.server = Some(tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        }));
    }

    /// Stops listening and ends every open stream.
    fn stop(&mut self) {
        self.backend.kill.send_replace(true);
        if let Some(server) = self.server.take() {
            server.abort();
        }
    }

    async fn restart(&mut self, decision: &'static str) {
        self.backend.decision.send_replace(decision);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", self.port))
            .await
            .unwrap();
        self.serve(listener);
    }

    fn set(&self, decision: &'static str) {
        self.backend.decision.send_replace(decision);
    }

    fn answer_plug(&self, answer: PlugAnswer) {
        self.backend.plug.send_replace(answer);
    }

    fn plug_requests(&self) -> Vec<Option<String>> {
        self.backend.plug_requests.lock().unwrap().clone()
    }

    fn connections(&self) -> usize {
        self.backend.connections.load(Ordering::SeqCst)
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

async fn display(
    State(backend): State<Backend>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    backend.connections.fetch_add(1, Ordering::SeqCst);
    let event = |data: &str| Ok(Event::default().event("display").data(data));
    let first = stream::once(futures::future::ready(event(*backend.decision.borrow())));
    let rest = match backend.mode {
        Mode::Normal => changes(backend.decision.subscribe()).map(event).boxed(),
        Mode::CloseAfterFirst => stream::empty().boxed(),
        Mode::Silent => stream::pending().boxed(),
    };
    let mut kill = backend.kill.subscribe();
    let ended = async move {
        let _ = kill.wait_for(|kill| *kill).await;
    };
    let events = first.chain(rest).take_until(ended);
    let keep_alive = match backend.mode {
        Mode::Silent => KeepAlive::new().interval(Duration::from_secs(3600)),
        _ => KeepAlive::new().interval(Duration::from_millis(200)),
    };
    Sse::new(events).keep_alive(keep_alive)
}

async fn agent_plug(
    State(backend): State<Backend>,
    headers: HeaderMap,
) -> axum::response::Response {
    let authorization = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    backend
        .plug_requests
        .lock()
        .unwrap()
        .push(authorization.clone());
    let answer = backend.plug.borrow().clone();
    match answer {
        PlugAnswer::Down => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        PlugAnswer::Status(code) => StatusCode::from_u16(code).unwrap().into_response(),
        PlugAnswer::CutOff => {
            // The headers and the first part go out, then the body breaks off.
            let parts = stream::once(async {
                Ok::<_, std::io::Error>(axum::body::Bytes::from("kind shelly\naddr"))
            })
            .chain(stream::once(async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Err(std::io::Error::other("cut off"))
            }));
            axum::body::Body::from_stream(parts).into_response()
        }
        PlugAnswer::Refused => StatusCode::UNAUTHORIZED.into_response(),
        PlugAnswer::Text(_)
            if authorization.as_deref() != Some(&format!("Bearer {AGENT_TOKEN}")) =>
        {
            StatusCode::UNAUTHORIZED.into_response()
        }
        PlugAnswer::Text(text) => text.into_response(),
    }
}

/// The values a watch channel takes after now.
fn changes(receiver: watch::Receiver<&'static str>) -> impl Stream<Item = &'static str> {
    stream::unfold(receiver, |mut receiver| async move {
        receiver.changed().await.ok()?;
        let value = *receiver.borrow_and_update();
        Some((value, receiver))
    })
}

/// How the fake `swaymsg` behaves.
#[derive(Clone, Copy)]
enum Swaymsg {
    Records,
    /// Every call fails, like a stale sway socket.
    Fails,
    /// The first call fails, later ones succeed.
    FailsOnce,
}

/// The agent script, run with a fake `swaymsg` first in `PATH`.
struct Agent {
    child: Child,
    calls: PathBuf,
    /// The `sleep` calls, when they are counted.
    sleeps: PathBuf,
    dir: PathBuf,
}

impl Agent {
    fn start(url: &str, failsafe_seconds: u32) -> Self {
        Self::start_with(url, failsafe_seconds, Swaymsg::Records)
    }

    fn start_with(url: &str, failsafe_seconds: u32, fake: Swaymsg) -> Self {
        Self::spawn(url, failsafe_seconds, SILENCE_SECONDS, fake, false, &[])
    }

    /// An agent with extra settings, such as power commands. The commands
    /// can append to the call log through `$CALLS`.
    fn start_with_settings(url: &str, failsafe_seconds: u32, settings: &[(&str, &str)]) -> Self {
        Self::spawn(
            url,
            failsafe_seconds,
            SILENCE_SECONDS,
            Swaymsg::Records,
            false,
            settings,
        )
    }

    /// An agent with a silence limit of 2 s, for the tests of that limit.
    fn start_with_short_silence(url: &str) -> Self {
        Self::spawn(url, 600, 2, Swaymsg::Records, false, &[])
    }

    /// An agent with the given silence limit whose `sleep` calls are
    /// counted. Only where needed: on macOS every new executable's first
    /// run is slow, which would delay the other tests.
    fn start_counting_sleeps(url: &str, silence_seconds: u32) -> Self {
        Self::spawn(url, 600, silence_seconds, Swaymsg::Records, true, &[])
    }

    /// An agent with a plug: its `curl` calls are recorded (`curl_calls`),
    /// and its log (`log`) and temporary files (`tmp`) kept for checks.
    fn start_with_plug(url: &str, failsafe_seconds: u32, settings: &[(&str, &str)]) -> Self {
        Self::spawn_full(
            url,
            failsafe_seconds,
            SILENCE_SECONDS,
            Swaymsg::Records,
            false,
            true,
            settings,
        )
    }

    fn spawn(
        url: &str,
        failsafe_seconds: u32,
        silence_seconds: u32,
        fake: Swaymsg,
        count_sleeps: bool,
        settings: &[(&str, &str)],
    ) -> Self {
        Self::spawn_full(
            url,
            failsafe_seconds,
            silence_seconds,
            fake,
            count_sleeps,
            false,
            settings,
        )
    }

    #[allow(clippy::too_many_lines, clippy::fn_params_excessive_bools)]
    fn spawn_full(
        url: &str,
        failsafe_seconds: u32,
        silence_seconds: u32,
        fake: Swaymsg,
        count_sleeps: bool,
        record_curl: bool,
        settings: &[(&str, &str)],
    ) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jukelight-agent-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        // Fresh: a run that was killed leaves its directory behind, and a
        // reused process id would find its old call log and times.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let calls = dir.join("calls");
        std::fs::write(&calls, "").unwrap();
        let swaymsg = dir.join("swaymsg");
        // Every call is recorded; a failing fake then exits with status 1.
        // With the time in whole seconds, for checks of "not too early",
        // written first: a test that sees the call can read its time.
        let record = format!(
            "date +%s >> '{}'\nprintf '%s\\n' \"$*\" >> '{}'",
            dir.join("switched").display(),
            calls.display()
        );
        let body = match fake {
            Swaymsg::Records => record,
            Swaymsg::Fails => format!("{record}\nexit 1"),
            Swaymsg::FailsOnce => format!(
                "{record}\n[ \"$(wc -l < '{calls}')\" -gt 1 ] || exit 1",
                calls = calls.display()
            ),
        };
        std::fs::write(&swaymsg, format!("#!/bin/sh\n{body}\n")).unwrap();
        Command::new("chmod")
            .arg("+x")
            .arg(&swaymsg)
            .status()
            .unwrap();

        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../host/display-agent/jukelight-display-agent");
        let system_path = std::env::var("PATH").unwrap_or_default();
        let sleeps = dir.join("sleeps");
        if count_sleeps {
            // Records the call, then runs the real `sleep`.
            std::fs::write(&sleeps, "").unwrap();
            let sleep = dir.join("sleep");
            std::fs::write(
                &sleep,
                format!(
                    "#!/bin/sh\necho \"$*\" >> '{}'\nPATH='{system_path}' exec sleep \"$@\"\n",
                    sleeps.display()
                ),
            )
            .unwrap();
            Command::new("chmod")
                .arg("+x")
                .arg(&sleep)
                .status()
                .unwrap();
        }
        if record_curl {
            // Records each argument list, then runs the real `curl`.
            let real = Command::new("sh")
                .args(["-c", "command -v curl"])
                .output()
                .unwrap();
            let real = String::from_utf8(real.stdout).unwrap().trim().to_owned();
            let curl = dir.join("curl");
            std::fs::write(
                &curl,
                format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec '{real}' \"$@\"\n",
                    dir.join("curl_calls").display()
                ),
            )
            .unwrap();
            Command::new("chmod").arg("+x").arg(&curl).status().unwrap();
            std::fs::create_dir_all(dir.join("tmp")).unwrap();
        }
        let path = format!("{}:{system_path}", dir.display());
        // Records the agent's start just before it runs, for the fail-safe
        // checks: the agent starts its fail-safe period right after.
        let child = Command::new("sh")
            .arg("-c")
            .arg(r#"date +%s > "$STARTED"; exec sh "$0""#)
            .arg(script)
            .env("STARTED", dir.join("started"))
            .envs(settings.iter().copied())
            .env("CALLS", &calls)
            .env("ATTEMPTS", dir.join("attempts"))
            .env("PATH", path)
            .env("JUKELIGHT_URL", url)
            .env("RETRY_SECONDS", "1")
            .env("SILENCE_SECONDS", silence_seconds.to_string())
            .env("FAILSAFE_SECONDS", failsafe_seconds.to_string())
            .env(
                "TMPDIR",
                if record_curl {
                    dir.join("tmp")
                } else {
                    std::env::temp_dir()
                },
            )
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("log")).unwrap())
            // Its own process group, so stopping it also stops its curl.
            .process_group(0)
            .spawn()
            .unwrap();
        Self {
            child,
            calls,
            sleeps,
            dir,
        }
    }

    /// The agent's exit status, if it ends within `limit`.
    async fn exit_status(&mut self, limit: Duration) -> Option<std::process::ExitStatus> {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Some(status);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        None
    }

    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.calls)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The Unix times, in whole seconds, written to the file `name` in the
    /// agent's directory: `started` just before the agent runs, `switched` by
    /// the fake `swaymsg`, `attempts` by a
    /// power command that writes `date +%s >> "$ATTEMPTS"`, each before its
    /// call. Times the fakes record don't depend on when the test wakes up.
    fn times(&self, name: &str) -> Vec<u64> {
        std::fs::read_to_string(self.dir.join(name))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().parse().unwrap())
            .collect()
    }

    /// What the agent logged on standard error.
    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("log")).unwrap_or_default()
    }

    /// Everything that could show a secret: every `curl` argument list, the
    /// log, and every file the agent wrote in its temporary folder.
    fn everything_visible(&self) -> String {
        let mut all = std::fs::read_to_string(self.dir.join("curl_calls")).unwrap_or_default();
        all.push_str(&self.log());
        let mut folders = vec![self.dir.join("tmp")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    folders.push(path);
                } else if kind.is_file()
                    && let Ok(text) = std::fs::read(&path)
                {
                    // Regular files only: reading the agent's stream pipe
                    // would block until the agent writes to it again.
                    all.push_str(&String::from_utf8_lossy(&text));
                }
            }
        }
        all
    }

    /// How many times the agent has started `sleep`.
    fn sleeps(&self) -> usize {
        std::fs::read_to_string(&self.sleeps)
            .unwrap()
            .lines()
            .count()
    }

    /// Waits until the recorded calls match, for at most `limit`.
    async fn wait_for(&self, expected: &[&str], limit: Duration) {
        let deadline = Instant::now() + limit;
        while self.calls() != expected {
            assert!(
                Instant::now() < deadline,
                "expected {expected:?}, recorded {:?}",
                self.calls()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Waits until `condition` holds for the recorded calls, for at most
    /// `limit`: for a state the agent passes through, not an exact moment.
    async fn wait_until(&self, what: &str, limit: Duration, condition: impl Fn(&[String]) -> bool) {
        let deadline = Instant::now() + limit;
        while !condition(&self.calls()) {
            assert!(
                Instant::now() < deadline,
                "expected {what}, recorded {:?}",
                self.calls()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

impl Drop for Agent {
    /// Kills the agent's whole process group (curl, watchdog, sleep), with
    /// SIGKILL so no deferred trap can keep it alive, and never waits long:
    /// a stuck clean-up must not hang the test run.
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", self.child.id())])
            .stderr(Stdio::null())
            .status();
        let deadline = Instant::now() + Duration::from_secs(5);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The silence limit of the tests that don't test it: long enough that a
/// stalled test run never makes the agent reconnect, which would apply the
/// decision again and add calls (DEV-47).
const SILENCE_SECONDS: u32 = 30;

/// The longest wait for something the agent must do. Waits end as soon as
/// it happens; under the load of the whole workspace's tests the agent's
/// processes start slowly, so its actions can come seconds late (DEV-47).
const PATIENCE: Duration = Duration::from_secs(10);

mod follow_the_display_decisions {
    use super::*;

    #[tokio::test]
    async fn decision_on() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let agent = Agent::start(&backend.url(), 600);
        agent.wait_for(&[ON], PATIENCE).await;
    }

    #[tokio::test]
    async fn decision_off() {
        let backend = TestBackend::start("off", Mode::Normal).await;
        let agent = Agent::start(&backend.url(), 600);
        agent.wait_for(&[OFF], PATIENCE).await;
    }

    #[tokio::test]
    async fn changes_follow_and_repeats_are_ignored() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let agent = Agent::start(&backend.url(), 600);
        agent.wait_for(&[ON], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, OFF], PATIENCE).await;
        backend.set("on");
        agent.wait_for(&[ON, OFF, ON], PATIENCE).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(agent.calls(), [ON, OFF, ON], "heartbeats change nothing");
    }
}

mod apply_the_decision_on_connect {
    use super::*;

    #[tokio::test]
    async fn reconnect_with_the_same_decision() {
        let backend = TestBackend::start("off", Mode::CloseAfterFirst).await;
        let agent = Agent::start(&backend.url(), 600);
        // It may reconnect again before the test looks, so at least twice.
        agent
            .wait_until("at least two off switches", PATIENCE, |calls| {
                calls.len() >= 2 && calls.iter().all(|call| call == OFF)
            })
            .await;
        assert!(
            backend.connections() >= 2,
            "connections: {}, calls: {:?}, switched at {:?}",
            backend.connections(),
            agent.calls(),
            agent.times("switched")
        );
    }
}

mod reconnect_to_the_backend {
    use super::*;

    #[tokio::test]
    async fn backend_restarts() {
        let mut backend = TestBackend::start("off", Mode::Normal).await;
        let agent = Agent::start(&backend.url(), 600);
        agent.wait_for(&[OFF], PATIENCE).await;

        backend.stop();
        tokio::time::sleep(Duration::from_secs(3)).await;
        backend.restart("on").await;
        let restarted = Instant::now();
        agent.wait_for(&[OFF, ON], Duration::from_secs(2)).await;
        assert!(restarted.elapsed() <= Duration::from_secs(2));
    }

    #[tokio::test]
    async fn silent_connection() {
        let backend = TestBackend::start("on", Mode::Silent).await;
        let agent = Agent::start_with_short_silence(&backend.url());
        // Silence limit 2 s, retry 1 s: a new connection after about 3 s,
        // and more every 3 s, each applying on: the test may look late.
        let deadline = Instant::now() + PATIENCE;
        while backend.connections() < 2 {
            assert!(Instant::now() < deadline, "no second connection");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        agent
            .wait_until("on, applied by each connection", PATIENCE, |calls| {
                calls.len() >= 2 && calls.iter().all(|call| call == ON)
            })
            .await;
    }
}

mod fail_safe_without_the_backend {
    use super::*;

    /// The fail-safe of 2 s switched off no earlier than 2 s after the
    /// agent started. The agent starts its period, in whole seconds, just
    /// after its recorded start, so a correct agent's whole-second
    /// difference is at least 2; load only makes it larger.
    pub(super) fn assert_fail_safe_not_early(agent: &Agent) {
        let started = agent.times("started")[0];
        let switched = agent.times("switched");
        assert!(
            switched[0] >= started + 2,
            "switched off {} s after the start",
            switched[0] - started
        );
    }

    #[tokio::test]
    async fn backend_unreachable() {
        let backend = TestBackend::unreachable().await;
        let agent = Agent::start(&backend.url(), 2);
        agent.wait_for(&[OFF], PATIENCE).await;
        assert_fail_safe_not_early(&agent);
        // Once, not on every retry.
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(agent.calls(), [OFF]);
    }

    #[tokio::test]
    async fn backend_back_after_the_fail_safe() {
        let mut backend = TestBackend::unreachable().await;
        let agent = Agent::start(&backend.url(), 2);
        agent.wait_for(&[OFF], PATIENCE).await;

        backend.restart("on").await;
        agent.wait_for(&[OFF, ON], PATIENCE).await;
    }
}

// Spec: display-agent, "Stop after repeated failed switches".
mod stop_after_repeated_failed_switches {
    use super::*;

    #[tokio::test]
    async fn stale_sway_session() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let mut agent = Agent::start_with(&backend.url(), 600, Swaymsg::Fails);
        agent.wait_for(&[ON], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, OFF], PATIENCE).await;
        backend.set("on");

        let status = agent.exit_status(PATIENCE).await.expect("the agent stops");
        assert_eq!(status.code(), Some(1));
        assert_eq!(agent.calls(), [ON, OFF, ON]);
    }

    #[tokio::test]
    async fn occasional_failure() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let mut agent = Agent::start_with(&backend.url(), 600, Swaymsg::FailsOnce);
        agent.wait_for(&[ON], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, OFF], PATIENCE).await;
        backend.set("on");
        agent.wait_for(&[ON, OFF, ON], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, OFF, ON, OFF], PATIENCE).await;

        assert_eq!(
            agent.exit_status(Duration::from_millis(500)).await,
            None,
            "keeps running"
        );
    }
}

// Spec: display-agent, "Stay idle while waiting".
mod stay_idle_while_waiting {
    use super::*;

    #[tokio::test]
    async fn quiet_connection() {
        let backend = TestBackend::start("on", Mode::Silent).await;
        let agent = Agent::start_counting_sleeps(&backend.url(), 60);
        agent.wait_for(&[ON], PATIENCE).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
        // Each check of the silence limit ends in a sleep.
        let checks = agent.sleeps();
        assert!(
            checks <= 2,
            "checked the silence limit {checks} times in 5 s"
        );
        assert_eq!(backend.connections(), 1, "the connection stays open");
    }

    // "Silence limit still applies": reconnect_to_the_backend::silent_connection.
}

const PLUG_ON: &str = "plug on";
const PLUG_OFF: &str = "plug off";
/// Power commands that record their call, like the fake `swaymsg`.
const RECORD_ON: &str = r#"echo "plug on" >> "$CALLS""#;
const RECORD_OFF: &str = r#"echo "plug off" >> "$CALLS""#;

// Spec: display-agent, "Run the power commands".
mod run_the_power_commands {
    use super::*;

    fn plug() -> [(&'static str, &'static str); 2] {
        [
            ("POWER_ON_COMMAND", RECORD_ON),
            ("POWER_OFF_COMMAND", RECORD_OFF),
        ]
    }

    #[tokio::test]
    async fn switch_on_with_a_power_on_command() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let agent = Agent::start_with_settings(&backend.url(), 600, &plug());
        agent.wait_for(&[ON, PLUG_ON], PATIENCE).await;
    }

    #[tokio::test]
    async fn switch_off_with_a_power_off_command() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let agent = Agent::start_with_settings(&backend.url(), 600, &plug());
        agent.wait_for(&[ON, PLUG_ON], PATIENCE).await;
        backend.set("off");
        agent
            .wait_for(&[ON, PLUG_ON, OFF, PLUG_OFF], PATIENCE)
            .await;
    }

    // "No power commands": follow_the_display_decisions, which records only swaymsg.
}

// Spec: display-agent, "Fail-safe without the backend", with a power-off command.
mod fail_safe_with_a_power_off_command {
    use super::fail_safe_without_the_backend::assert_fail_safe_not_early;
    use super::*;

    #[tokio::test]
    async fn backend_unreachable_with_a_power_off_command() {
        let backend = TestBackend::unreachable().await;
        let agent =
            Agent::start_with_settings(&backend.url(), 2, &[("POWER_OFF_COMMAND", RECORD_OFF)]);
        agent.wait_for(&[OFF, PLUG_OFF], PATIENCE).await;
        assert_fail_safe_not_early(&agent);
        // Once, not on every retry.
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(agent.calls(), [OFF, PLUG_OFF]);
    }
}

// Spec: display-agent, "Retry a failing power command".
mod retry_a_failing_power_command {
    use super::*;

    #[tokio::test]
    async fn plug_unreachable_for_a_while() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        // Fails until it has been called 3 times.
        let fails_twice =
            r#"echo "plug on" >> "$CALLS"; [ "$(grep -c 'plug on' "$CALLS")" -ge 3 ]"#;
        let mut agent =
            Agent::start_with_settings(&backend.url(), 600, &[("POWER_ON_COMMAND", fails_twice)]);
        // Waits of 1 s, then 2 s: the third call after about 3 s.
        agent
            .wait_for(&[ON, PLUG_ON, PLUG_ON, PLUG_ON], PATIENCE)
            .await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            agent.calls(),
            [ON, PLUG_ON, PLUG_ON, PLUG_ON],
            "no more after success"
        );
        assert_eq!(
            agent.exit_status(Duration::from_millis(100)).await,
            None,
            "keeps running"
        );
    }

    #[tokio::test]
    async fn plug_keeps_refusing() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let always_fails = r#"date +%s >> "$ATTEMPTS"; echo "plug on" >> "$CALLS"; exit 1"#;
        let agent =
            Agent::start_with_settings(&backend.url(), 600, &[("POWER_ON_COMMAND", always_fails)]);
        // Waits of 1 s, then 2 s, then 4 s: attempts at about 0, 1, 3 and
        // 7 s, so 3 in the first 6 s. Checked with the times the command
        // records: moments at least n s apart are also at least n whole
        // seconds apart, and load only makes the waits longer.
        // At least: a fifth attempt may come before the test looks.
        agent
            .wait_until("on, then 4 power-on attempts", PATIENCE * 2, |calls| {
                calls.len() >= 5 && calls[0] == ON && calls[1..].iter().all(|c| c == PLUG_ON)
            })
            .await;
        let attempts = agent.times("attempts");
        let waits: Vec<u64> = attempts.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            waits[0] >= 1 && waits[1] >= 2 && waits[2] >= 4,
            "retries back off: waits of {waits:?} s"
        );
    }

    #[tokio::test]
    async fn decision_changes_while_retrying() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let always_fails = r#"echo "plug on" >> "$CALLS"; exit 1"#;
        let agent = Agent::start_with_settings(
            &backend.url(),
            600,
            &[
                ("POWER_ON_COMMAND", always_fails),
                ("POWER_OFF_COMMAND", RECORD_OFF),
            ],
        );
        agent.wait_for(&[ON, PLUG_ON, PLUG_ON], PATIENCE).await;
        backend.set("off");
        let deadline = Instant::now() + PATIENCE;
        while !agent
            .calls()
            .ends_with(&[OFF.to_owned(), PLUG_OFF.to_owned()])
        {
            assert!(Instant::now() < deadline, "recorded {:?}", agent.calls());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let switched_off = agent.calls().len();
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(
            agent.calls().len(),
            switched_off,
            "no power-on retries after the decision off: {:?}",
            agent.calls()
        );
    }
}

/// A Shelly Gen 2+ on a local port: `Switch.Set` with SHA-256 digest
/// authentication as `admin`, as the real plug checks it.
struct FakeShelly {
    port: u16,
    /// Each `Switch.Set`: its `on` value, and whether the password was right.
    switches: Arc<Mutex<Vec<(String, bool)>>>,
}

const REALM: &str = "shellyplugmg3-aabbccddeeff";
const NONCE: &str = "6587e34a";
const PLUG_PASSWORD: &str = "example-plug-password";

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Whether `authorization` is a digest answer for `admin` and `password`.
fn digest_is_right(authorization: &str, password: &str) -> bool {
    let Some(fields) = authorization.strip_prefix("Digest ") else {
        return false;
    };
    let field = |name: &str| {
        fields.split(',').find_map(|pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name).then(|| value.trim_matches('"').to_owned())
        })
    };
    let (Some(user), Some(uri), Some(nc), Some(cnonce), Some(qop), Some(response)) = (
        field("username"),
        field("uri"),
        field("nc"),
        field("cnonce"),
        field("qop"),
        field("response"),
    ) else {
        return false;
    };
    let ha1 = sha256_hex(&format!("{user}:{REALM}:{password}"));
    let ha2 = sha256_hex(&format!("GET:{uri}"));
    user == "admin" && response == sha256_hex(&format!("{ha1}:{NONCE}:{nc}:{cnonce}:{qop}:{ha2}"))
}

impl FakeShelly {
    async fn start() -> Self {
        Self::start_with_password(PLUG_PASSWORD).await
    }

    async fn start_with_password(password: &'static str) -> Self {
        let switches: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let recorded = Arc::clone(&switches);
        let app = Router::new().route(
            "/rpc/Switch.Set",
            get(
                move |headers: HeaderMap, query: axum::extract::RawQuery| {
                    let recorded = Arc::clone(&recorded);
                    async move {
                        let on = query
                            .0
                            .unwrap_or_default()
                            .split('&')
                            .find_map(|pair| pair.strip_prefix("on=").map(str::to_owned))
                            .unwrap_or_default();
                        let Some(authorization) = headers
                            .get(header::AUTHORIZATION)
                            .and_then(|value| value.to_str().ok())
                        else {
                            let challenge = format!(
                                "Digest qop=\"auth\", realm=\"{REALM}\", nonce=\"{NONCE}\", algorithm=SHA-256"
                            );
                            return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, challenge)])
                                .into_response();
                        };
                        let right = digest_is_right(authorization, password);
                        recorded.lock().unwrap().push((on, right));
                        if right {
                            r#"{"was_on": false}"#.into_response()
                        } else {
                            StatusCode::UNAUTHORIZED.into_response()
                        }
                    }
                },
            ),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self { port, switches }
    }

    fn switches(&self) -> Vec<(String, bool)> {
        self.switches.lock().unwrap().clone()
    }

    /// The `on` values of the switches with the right password.
    fn switched(&self) -> Vec<String> {
        self.switches()
            .into_iter()
            .filter(|(_, right)| *right)
            .map(|(on, _)| on)
            .collect()
    }

    async fn wait_for(&self, expected: &[&str], limit: Duration) {
        let deadline = Instant::now() + limit;
        while self.switched() != expected {
            assert!(
                Instant::now() < deadline,
                "expected {expected:?}, the plug got {:?}",
                self.switches()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// The plug settings as Jukelight answers them, for a plug at 127.0.0.1.
fn plug_settings(password: &str) -> PlugAnswer {
    use base64::Engine as _;
    PlugAnswer::Text(format!(
        "kind shelly\naddress 127.0.0.1\npassword-base64 {}\n",
        base64::engine::general_purpose::STANDARD.encode(password)
    ))
}

/// The agent's settings for a fake Shelly: the token and the plug's port.
fn plug_env(shelly: &FakeShelly) -> Vec<(&'static str, String)> {
    vec![
        ("JUKELIGHT_AGENT_TOKEN", AGENT_TOKEN.to_owned()),
        ("PLUG_PORT", shelly.port.to_string()),
    ]
}

fn as_pairs<'a>(settings: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    settings
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect()
}

// Spec: display-agent, "Plug settings from Jukelight".
mod plug_settings_from_jukelight {
    use super::*;

    #[tokio::test]
    async fn plug_settings_before_a_switch() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let _agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));

        shelly.wait_for(&["true"], PATIENCE).await;
        assert_eq!(
            backend
                .plug_requests()
                .first()
                .cloned()
                .flatten()
                .as_deref(),
            Some(format!("Bearer {AGENT_TOKEN}").as_str())
        );
    }

    #[tokio::test]
    async fn jukelight_gone_the_last_settings_kept() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let _agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.answer_plug(PlugAnswer::Down);
        backend.set("off");

        shelly.wait_for(&["true", "false"], PATIENCE).await;
    }

    #[tokio::test]
    async fn plug_removed_in_the_admin_app() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.answer_plug(PlugAnswer::Text("none\n".into()));
        backend.set("off");
        agent.wait_for(&[ON, OFF], PATIENCE).await;
        tokio::time::sleep(Duration::from_millis(500)).await;

        assert_eq!(shelly.switched(), ["true"], "no plug is switched");
    }

    #[tokio::test]
    async fn no_agent_token() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let settings = [("PLUG_PORT", shelly.port.to_string())];
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&settings));
        agent.wait_for(&[ON], PATIENCE).await;
        tokio::time::sleep(Duration::from_millis(500)).await;

        assert_eq!(backend.plug_requests(), Vec::<Option<String>>::new());
        assert_eq!(shelly.switches(), Vec::<(String, bool)>::new());
    }

    #[tokio::test]
    async fn a_refused_token_is_logged_once_and_the_settings_stay() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.answer_plug(PlugAnswer::Refused);
        backend.set("off");
        shelly.wait_for(&["true", "false"], PATIENCE).await;
        backend.set("on");
        shelly.wait_for(&["true", "false", "true"], PATIENCE).await;

        assert_eq!(
            agent.log().matches("refused the agent token").count(),
            1,
            "{}",
            agent.log()
        );
    }
}

// Spec: display-agent, "Switch a Shelly plug", "Fail-safe without the
// backend" ("Backend unreachable with plug settings") and "Run the power
// commands" ("Commands win over plug settings").
mod switch_a_shelly_plug {
    use super::*;

    #[tokio::test]
    async fn switch_the_plug_on_and_off() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;
        backend.set("off");
        shelly.wait_for(&["true", "false"], PATIENCE).await;
        agent.wait_for(&[ON, OFF], PATIENCE).await;
    }

    #[tokio::test]
    async fn a_wrong_password_backs_off() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings("wrong-password"));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        agent.wait_for(&[ON], PATIENCE).await;
        let first = Instant::now();
        while shelly.switches().is_empty() {
            assert!(first.elapsed() < PATIENCE, "the plug got nothing");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        tokio::time::sleep(Duration::from_millis(3600)).await;

        let refused = shelly.switches();
        assert!(refused.iter().all(|(_, right)| !right));
        assert_eq!(
            refused.len(),
            3,
            "after waits of 1 and 2 seconds: {refused:?}"
        );
        assert_eq!(
            agent.log().matches("failed; retrying").count(),
            1,
            "{}",
            agent.log()
        );
    }

    #[tokio::test]
    async fn the_password_and_the_token_stay_out_of_sight() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;
        backend.set("off");
        shelly.wait_for(&["true", "false"], PATIENCE).await;

        let visible = agent.everything_visible();
        assert!(
            visible.contains("Switch.Set"),
            "the curl calls were recorded: {visible}"
        );
        assert!(
            !visible.contains(PLUG_PASSWORD),
            "the password is visible: {visible}"
        );
        assert!(
            !visible.contains(AGENT_TOKEN),
            "the token is visible: {visible}"
        );
    }

    #[tokio::test]
    async fn backend_unreachable_with_plug_settings() {
        let mut backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let _agent = Agent::start_with_plug(&backend.url(), 2, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.stop();

        shelly.wait_for(&["true", "false"], PATIENCE).await;
    }

    #[tokio::test]
    async fn commands_win_over_plug_settings() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let mut settings = plug_env(&shelly);
        settings.push((
            "POWER_ON_COMMAND",
            "echo power-on-command >> \"$CALLS\"".to_owned(),
        ));
        settings.push((
            "POWER_OFF_COMMAND",
            "echo power-off-command >> \"$CALLS\"".to_owned(),
        ));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&settings));
        agent.wait_for(&[ON, "power-on-command"], PATIENCE).await;
        backend.set("off");
        agent
            .wait_for(
                &[ON, "power-on-command", OFF, "power-off-command"],
                PATIENCE,
            )
            .await;

        assert_eq!(shelly.switches(), Vec::<(String, bool)>::new());
        assert_eq!(
            agent.log().matches("ignoring the plug settings").count(),
            1,
            "{}",
            agent.log()
        );
    }

    #[tokio::test]
    async fn an_ipv6_address_goes_in_brackets() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        backend.answer_plug(PlugAnswer::Text(
            "kind shelly\naddress fd00::60\npassword-base64 ZXhhbXBsZQ==\n".into(),
        ));
        let settings = [
            ("JUKELIGHT_AGENT_TOKEN", AGENT_TOKEN.to_owned()),
            ("PLUG_PORT", "9".to_owned()),
        ];
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&settings));
        agent.wait_for(&[ON], PATIENCE).await;
        let deadline = Instant::now() + PATIENCE;
        while !agent.everything_visible().contains("Switch.Set") {
            assert!(
                Instant::now() < deadline,
                "no switch was tried: {}",
                agent.everything_visible()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            agent
                .everything_visible()
                .contains("http://[fd00::60]:9/rpc/Switch.Set?id=0&on=true"),
            "{}",
            agent.everything_visible()
        );
    }
}

// Found in review (#75).
mod found_in_review {
    use super::*;

    /// A newer switch stops the whole older one, the command it started too.
    #[tokio::test]
    async fn a_slow_power_on_command_stopped_by_a_newer_off_never_finishes() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let settings = [
            ("POWER_ON_COMMAND", "sleep 1; echo old-on >> \"$CALLS\""),
            ("POWER_OFF_COMMAND", "echo off-command >> \"$CALLS\""),
        ];
        let agent = Agent::start_with_settings(&backend.url(), 600, &settings);
        agent.wait_for(&[ON], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, OFF, "off-command"], PATIENCE).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(
            agent.calls(),
            [ON, OFF, "off-command"],
            "the old on never finished"
        );
    }

    #[tokio::test]
    async fn a_password_with_a_line_break_works_and_stays_out_of_the_log() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start_with_password("example\nplug-pass\"word\\").await;
        backend.answer_plug(plug_settings("example\nplug-pass\"word\\"));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;
        let visible = agent.everything_visible();
        assert!(
            !visible.contains("plug-pass"),
            "part of the password is visible: {visible}"
        );
    }

    #[tokio::test]
    async fn a_cut_off_answer_keeps_the_last_settings() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let _agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.answer_plug(PlugAnswer::CutOff);
        backend.set("off");

        shelly.wait_for(&["true", "false"], PATIENCE).await;
    }

    #[tokio::test]
    async fn a_403_is_logged_once_and_the_settings_stay() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&plug_env(&shelly)));
        shelly.wait_for(&["true"], PATIENCE).await;

        backend.answer_plug(PlugAnswer::Status(403));
        backend.set("off");
        shelly.wait_for(&["true", "false"], PATIENCE).await;
        backend.set("on");
        shelly.wait_for(&["true", "false", "true"], PATIENCE).await;

        let log = agent.log();
        assert_eq!(log.matches("HTTP 403").count(), 1, "{log}");
        assert!(log.contains("localhost"), "{log}");
    }

    #[tokio::test]
    async fn only_a_power_on_command_and_the_plug_is_never_switched() {
        let backend = TestBackend::start("on", Mode::Normal).await;
        let shelly = FakeShelly::start().await;
        backend.answer_plug(plug_settings(PLUG_PASSWORD));
        let mut settings = plug_env(&shelly);
        settings.push((
            "POWER_ON_COMMAND",
            "echo on-command >> \"$CALLS\"".to_owned(),
        ));
        let agent = Agent::start_with_plug(&backend.url(), 600, &as_pairs(&settings));
        agent.wait_for(&[ON, "on-command"], PATIENCE).await;
        backend.set("off");
        agent.wait_for(&[ON, "on-command", OFF], PATIENCE).await;
        tokio::time::sleep(Duration::from_millis(500)).await;

        assert_eq!(shelly.switches(), Vec::<(String, bool)>::new());
    }
}
