use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use jukelight_domain::{Settings, Timestamp};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::{AdminAccount, AdminRepository, Clock, NewSession, StorageError};

/// The setup code's characters: no 0, O, 1, I or L, which look alike.
pub const SETUP_CODE_ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const SETUP_CODE_LENGTH: usize = 8;
/// How long after a start the admin can be created without the code, while
/// no browser on this machine has received it.
const SETUP_WINDOW: Duration = Duration::from_mins(15);
const SESSION: Duration = Duration::from_hours(30 * 24);
const MIN_PASSWORD_CHARS: usize = 10;
const MAX_USERNAME_CHARS: usize = 32;
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_mins(1);

/// How far setup has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupState {
    NeedsAdmin,
    NeedsPlayer,
    Ready,
}

/// The setup state, whether a player is set, and the setup code when the
/// asker may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupView {
    pub state: SetupState,
    /// Whether a player is set (a fake player counts).
    pub player: bool,
    pub code: Option<String>,
}

/// A request to create the admin.
pub struct NewAdmin {
    pub username: String,
    pub password: String,
    pub code: Option<String>,
}

/// A login: the token for the cookie, never logged or shown.
pub struct Session {
    pub token: String,
    pub expires_at: Timestamp,
}

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("an admin already exists")]
    AdminExists,
    #[error("the username needs 1 to {MAX_USERNAME_CHARS} characters")]
    InvalidUsername,
    #[error("the password needs at least {MIN_PASSWORD_CHARS} characters")]
    ShortPassword,
    #[error("the setup code is wrong; the kiosk shows the current one")]
    WrongCode,
    #[error("setup is closed; restart Jukelight to open setup again")]
    SetupClosed,
    #[error("wrong username or password")]
    WrongCredentials,
    #[error("too many attempts; try again in a minute")]
    TooManyAttempts,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// Setup, the admin account, logins and sessions.
///
/// While no admin exists, a setup code is held, new at every start (and
/// after the admin is removed); only browsers on this machine receive it.
/// Until one has, the admin can be created without it for 15 minutes.
pub struct AdminService {
    repository: Arc<dyn AdminRepository>,
    settings: watch::Receiver<Settings>,
    fake_player: bool,
    clock: Arc<dyn Clock>,
    setup: Mutex<Setup>,
    failures: Mutex<HashMap<IpAddr, Failures>>,
}

struct Setup {
    /// `None` while an admin exists.
    code: Option<String>,
    window_opened: Timestamp,
    code_given: bool,
    /// Whether an admin existed at the last look, to notice its removal.
    admin_seen: bool,
}

#[derive(Default)]
struct Failures {
    /// Finished failures since the last success.
    in_a_row: u32,
    /// Attempts still being checked; they count towards the limit.
    checking: u32,
    locked_until: Option<Timestamp>,
}

impl AdminService {
    /// `fake_player`: a fake device counts as a set player.
    pub fn new(
        repository: Arc<dyn AdminRepository>,
        settings: watch::Receiver<Settings>,
        fake_player: bool,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let now = clock.now();
        // Noted at start, so a `reset-admin` before any setup request still
        // opens a new window.
        let admin_seen = matches!(repository.admin(), Ok(Some(_)));
        Self {
            repository,
            settings,
            fake_player,
            clock,
            setup: Mutex::new(Setup {
                code: (!admin_seen).then(new_code),
                window_opened: now,
                code_given: false,
                admin_seen,
            }),
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// The setup state; with the code for a request from this machine
    /// while no admin exists.
    pub fn setup(&self, from_this_machine: bool) -> Result<SetupView, StorageError> {
        let mut setup = lock(&self.setup);
        let admin = self.repository.admin()?.is_some();
        self.bring_up_to_date(&mut setup, admin);
        let code = match (&setup.code, from_this_machine) {
            (Some(code), true) => Some(code.clone()),
            _ => None,
        };
        if code.is_some() {
            setup.code_given = true;
        }
        drop(setup);
        let player = self.fake_player || self.settings.borrow().player().is_some();
        let state = match (admin, player) {
            (false, _) => SetupState::NeedsAdmin,
            (true, false) => SetupState::NeedsPlayer,
            (true, true) => SetupState::Ready,
        };
        Ok(SetupView {
            state,
            player,
            code,
        })
    }

    /// Creates the admin and logs it in: with the current code, or without
    /// one while the setup window is open. The admin and its first session
    /// are stored together.
    pub fn create_admin(&self, from: IpAddr, request: &NewAdmin) -> Result<Session, AdminError> {
        let username = request.username.trim();
        if username.is_empty() || username.chars().count() > MAX_USERNAME_CHARS {
            return Err(AdminError::InvalidUsername);
        }
        if request.password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(AdminError::ShortPassword);
        }
        let attempt = self.begin_attempt(from)?;
        // Held until the admin is stored: a browser on this machine that
        // receives the code meanwhile closes the window for requests still
        // on their way, not only for later ones.
        let mut setup = lock(&self.setup);
        let admin = self.repository.admin()?.is_some();
        if admin {
            return Err(AdminError::AdminExists);
        }
        self.bring_up_to_date(&mut setup, admin);
        let now = self.clock.now();
        match (&request.code, &setup.code) {
            (Some(sent), Some(code)) if same(sent.trim(), code) => {}
            (Some(_), _) => return Err(attempt.failed(AdminError::WrongCode)),
            (None, _) if setup.code_given => return Err(attempt.failed(AdminError::WrongCode)),
            (None, _) if now.since(setup.window_opened) >= SETUP_WINDOW => {
                return Err(AdminError::SetupClosed);
            }
            (None, _) => {}
        }
        let account = AdminAccount {
            id: random_hex::<16>()?,
            username: username.to_owned(),
            password_hash: hash_password(&request.password)?,
        };
        let (session, stored) = self.new_session()?;
        if !self.repository.create_admin(&account, &stored)? {
            return Err(AdminError::AdminExists);
        }
        self.bring_up_to_date(&mut setup, true);
        drop(setup);
        attempt.succeeded();
        Ok(session)
    }

    /// Logs the admin in. The same answer for an unknown username as for a
    /// wrong password; 5 failures in a row lock the address for a minute.
    pub fn login(
        &self,
        from: IpAddr,
        username: &str,
        password: &str,
    ) -> Result<Session, AdminError> {
        let attempt = self.begin_attempt(from)?;
        let account = self.repository.admin()?;
        let verified = account.filter(|account| {
            // Verify even for a wrong username, so the answer takes as long.
            let matches = verify_password(password, &account.password_hash);
            matches && account.username == username.trim()
        });
        let Some(account) = verified else {
            return Err(attempt.failed(AdminError::WrongCredentials));
        };
        let (session, stored) = self.new_session()?;
        // Refused when `reset-admin` removed this admin since the password
        // was checked: its session must not work for the next admin.
        if !self.repository.add_session(&account.id, &stored)? {
            return Err(AdminError::WrongCredentials);
        }
        attempt.succeeded();
        Ok(session)
    }

    pub fn logout(&self, token: &str) -> Result<(), StorageError> {
        self.repository.remove_session(&token_hash(token))
    }

    /// The admin's username for a valid session of the current admin, or
    /// `None`.
    pub fn check(&self, token: &str) -> Result<Option<String>, StorageError> {
        let Some(session) = self.repository.session(&token_hash(token))? else {
            return Ok(None);
        };
        if self.clock.now() >= session.expires_at {
            return Ok(None);
        }
        Ok(Some(session.username))
    }

    /// Brings the setup up to date with whether an admin exists: a code is
    /// dropped once one does, and a new code and window start once it is
    /// removed.
    fn bring_up_to_date(&self, setup: &mut Setup, admin: bool) {
        if admin {
            setup.code = None;
            setup.admin_seen = true;
        } else if setup.admin_seen || setup.code.is_none() {
            *setup = Setup {
                code: Some(new_code()),
                window_opened: self.clock.now(),
                code_given: false,
                admin_seen: false,
            };
        }
    }

    /// A new session: the token for the cookie, and its hash to store.
    fn new_session(&self) -> Result<(Session, NewSession), StorageError> {
        let token = random_hex::<32>()?;
        let expires_at = self.clock.now().plus(SESSION);
        let stored = NewSession {
            token_hash: token_hash(&token),
            expires_at,
        };
        Ok((Session { token, expires_at }, stored))
    }

    /// Counts an attempt as soon as it starts, so attempts sent at once
    /// can't all pass the lockout check before any of them fails: while
    /// the failures and the attempts being checked reach the limit, more
    /// are refused.
    fn begin_attempt(&self, from: IpAddr) -> Result<Attempt<'_>, AdminError> {
        let now = self.clock.now();
        let mut failures = lock(&self.failures);
        let entry = failures.entry(from).or_default();
        if entry.locked_until.is_some_and(|until| now >= until) {
            entry.locked_until = None;
            entry.in_a_row = 0;
        }
        if entry.locked_until.is_some() || entry.in_a_row + entry.checking >= MAX_FAILURES {
            return Err(AdminError::TooManyAttempts);
        }
        entry.checking += 1;
        Ok(Attempt {
            service: self,
            from,
            outcome: Outcome::NotAGuess,
        })
    }
}

/// An attempt being checked. A wrong password or code counts as a failure
/// ([`Attempt::failed`]); success clears the finished failures
/// ([`Attempt::succeeded`]), not those of attempts still being checked;
/// anything else (an error, a closed window) counts as nothing.
struct Attempt<'a> {
    service: &'a AdminService,
    from: IpAddr,
    outcome: Outcome,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    NotAGuess,
    Failed,
    Succeeded,
}

impl Attempt<'_> {
    fn failed(mut self, error: AdminError) -> AdminError {
        self.outcome = Outcome::Failed;
        error
    }

    fn succeeded(mut self) {
        self.outcome = Outcome::Succeeded;
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        let now = self.service.clock.now();
        let mut failures = lock(&self.service.failures);
        let Some(entry) = failures.get_mut(&self.from) else {
            return;
        };
        entry.checking = entry.checking.saturating_sub(1);
        match self.outcome {
            Outcome::NotAGuess => {}
            Outcome::Failed => {
                entry.in_a_row += 1;
                if entry.in_a_row >= MAX_FAILURES {
                    entry.locked_until = Some(now.plus(LOCKOUT));
                }
            }
            Outcome::Succeeded => {
                entry.in_a_row = 0;
                entry.locked_until = None;
            }
        }
        if entry.checking == 0 && entry.in_a_row == 0 && entry.locked_until.is_none() {
            failures.remove(&self.from);
        }
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

fn new_code() -> String {
    let alphabet: Vec<char> = SETUP_CODE_ALPHABET.chars().collect();
    let mut code = String::with_capacity(SETUP_CODE_LENGTH);
    while code.len() < SETUP_CODE_LENGTH {
        let mut byte = [0u8; 1];
        // Without the system's randomness Jukelight can't run safely.
        #[allow(clippy::expect_used)]
        getrandom::fill(&mut byte).expect("the system's random numbers");
        // Rejection sampling keeps every character equally likely.
        let index = usize::from(byte[0]);
        if index < alphabet.len() * (256 / alphabet.len()) {
            code.push(alphabet[index % alphabet.len()]);
        }
    }
    code
}

/// Compares in time independent of where the texts differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

pub(crate) fn random_hex<const N: usize>() -> Result<String, StorageError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|error| StorageError(error.to_string()))?;
    Ok(hex(&bytes))
}

fn hash_password(password: &str) -> Result<String, StorageError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| StorageError(format!("cannot hash the password: {error}")))
}

fn verify_password(password: &str, hash: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), hash)
        .is_ok()
}

pub(crate) fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
