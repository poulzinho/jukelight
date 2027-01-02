//! Behaviour every `DeviceMonitor`, `SessionProvider`, `SettingsRepository`
//! and `AdminRepository` must show.
//!
//! Each adapter runs [`device_monitor_contract`] or
//! [`session_provider_contract`] with a harness that controls the system
//! behind it.

// A contract suite reports a broken rule by panicking, like an assertion.
#![allow(clippy::expect_used)]

use std::time::Duration;

use futures::StreamExt;
use futures::stream::BoxStream;
use std::collections::BTreeMap;

use jukelight_domain::{Content, DeviceSnapshot, PlugKind, Settings, SettingsChange, Timestamp};

use crate::{
    AdminAccount, AdminRepository, AdminSession, AgentTokenRepository, DeviceMonitor, NewSession,
    Secret, SecretName, SecretStore, SecretValue, SessionProvider, SettingsRepository,
    StoredAgentToken,
};

/// How long the contract waits for an expected snapshot.
const WAIT: Duration = Duration::from_secs(5);

/// Controls the device behind a monitor under test.
pub trait DeviceHarness: Send + Sync {
    fn make_unreachable(&self);
    fn make_reachable(&self);
}

/// Runs the device monitor contract and panics with a description of the
/// first broken rule.
pub async fn device_monitor_contract(monitor: &dyn DeviceMonitor, harness: &dyn DeviceHarness) {
    let mut snapshots = monitor.snapshots();

    // 1. A reachable device is reported online, with its identity.
    let online = next_matching(&mut snapshots, |s| s.online)
        .await
        .expect("an online snapshot while the device is reachable");
    assert!(
        !online.name.is_empty(),
        "online snapshot without a device name"
    );
    assert!(
        !online.player_key.is_empty(),
        "online snapshot without a player key"
    );

    // 2. An unreachable device is reported offline, keeping the last content
    //    so the kiosk can keep showing it.
    harness.make_unreachable();
    let offline = next_matching(&mut snapshots, |s| !s.online)
        .await
        .expect("an offline snapshot after the device became unreachable");
    assert_eq!(
        offline.content.as_ref().map(|c| &c.track),
        online.content.as_ref().map(|c| &c.track)
    );

    // 3. The device is reported online again once it is back.
    harness.make_reachable();
    next_matching(&mut snapshots, |s| s.online)
        .await
        .expect("an online snapshot after the device came back");
}

async fn next_matching(
    snapshots: &mut BoxStream<'static, DeviceSnapshot>,
    matches: impl Fn(&DeviceSnapshot) -> bool,
) -> Option<DeviceSnapshot> {
    tokio::time::timeout(WAIT, async {
        while let Some(snapshot) = snapshots.next().await {
            if matches(&snapshot) {
                return Some(snapshot);
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
}

/// Controls the system behind a session provider under test.
pub trait ProviderHarness: Send + Sync {
    /// A device report the provider must claim.
    fn claimed_device(&self) -> DeviceSnapshot;
    /// A device report the provider must not claim.
    fn unclaimed_device(&self) -> DeviceSnapshot;
    fn make_unreachable(&self);
    fn make_reachable(&self);
    /// Makes the provider's source report different content.
    fn change_content(&self);
}

/// Runs the session provider contract and panics with a description of the
/// first broken rule.
pub async fn session_provider_contract(
    provider: &dyn SessionProvider,
    harness: &dyn ProviderHarness,
) {
    // 1. Claims are decided offline, from configuration and the device alone.
    harness.make_unreachable();
    assert!(
        provider.claims(&harness.claimed_device()),
        "claim must not depend on reaching the provider"
    );
    assert!(
        !provider.claims(&harness.unclaimed_device()),
        "must not claim a device it does not drive"
    );

    // 2. While reachable and followed, the provider has content.
    harness.make_reachable();
    provider.follow(&harness.claimed_device());
    let first = wait_for(provider, Option::is_some)
        .await
        .expect("content while the provider is reachable");

    // 3. A content change publishes an update tick and new content.
    let mut updates = provider.updates();
    harness.change_content();
    tokio::time::timeout(WAIT, updates.next())
        .await
        .expect("an update tick after the content changed")
        .expect("the update stream must not end");
    wait_for(provider, |content| {
        content.is_some() && *content != Some(first.clone())
    })
    .await
    .expect("new content after the change");

    // 4. Unreachable: no content. 5. Back: content again.
    harness.make_unreachable();
    wait_for(provider, Option::is_none)
        .await
        .expect("no content while the provider is unreachable");
    harness.make_reachable();
    wait_for(provider, Option::is_some)
        .await
        .expect("content again after the provider came back");
}

/// Polls `provider.content()` until it matches, for at most `WAIT`.
async fn wait_for(
    provider: &dyn SessionProvider,
    matches: impl Fn(&Option<Content>) -> bool,
) -> Option<Content> {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let content = provider.content();
        if matches(&content) {
            return Some(content.unwrap_or_else(placeholder));
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Stands in for "matched no content" so `wait_for` can return `Some`.
fn placeholder() -> Content {
    Content {
        track: jukelight_domain::Track {
            title: String::new(),
            artists: Vec::new(),
            album: None,
        },
        artwork: None,
        position: None,
        quality: None,
        delivery: None,
        queue: jukelight_domain::QueueView::NotApplicable,
        service: None,
        palette: None,
        speakers: Vec::new(),
        held: false,
    }
}

/// Runs the settings repository contract on an empty repository and panics
/// with a description of the first broken rule.
pub fn settings_repository_contract(repository: &dyn SettingsRepository) {
    // 1. Nothing is stored before the first save.
    assert_eq!(
        repository.load().expect("load from an empty repository"),
        None,
        "an empty repository loads no settings"
    );

    // 2. Every setting comes back as saved.
    let full = Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            grace_minutes: Some(5),
            input_limit_minutes: Some(0),
            speaker_names: Some(BTreeMap::from([
                ("Example Portable Speaker".into(), "Kitchen".into()),
                ("Example Web Player".into(), "Office".into()),
            ])),
            output_speaker: Some(Some("Example Speaker".into())),
            music_assistant: Some(Some("http://192.168.1.50:8095".into())),
            plug: Some(Some((PlugKind::ShellyGen2, "192.168.1.60".into()))),
        })
        .expect("valid example settings");
    repository.save(&full).expect("save the settings");
    assert!(
        !repository
            .stored_before_music_assistant()
            .expect("read the stored version"),
        "settings saved by this version need no Music Assistant import"
    );
    assert_eq!(
        repository.load().expect("load the saved settings"),
        Some(full.clone()),
        "the saved settings load as saved"
    );

    // 3. A save replaces everything, cleared settings included.
    let cleared = full
        .change(SettingsChange {
            player: Some(None),
            speaker_names: Some(BTreeMap::new()),
            output_speaker: Some(None),
            ..SettingsChange::default()
        })
        .expect("valid cleared settings");
    repository
        .save(&cleared)
        .expect("save the cleared settings");
    assert_eq!(
        repository.load().expect("load the cleared settings"),
        Some(cleared),
        "a save replaces the stored settings, cleared ones included"
    );
}

/// Runs the admin repository contract on an empty repository and panics
/// with a description of the first broken rule.
pub fn admin_repository_contract(repository: &dyn AdminRepository) {
    let account = AdminAccount {
        id: "account-1".into(),
        username: "admin".into(),
        password_hash: "$argon2id$v=19$m=19456,t=2,p=1$example$example".into(),
    };
    let expires = Timestamp::from_millis(2_000_000_000_000);
    let session = |hash: &str| NewSession {
        token_hash: hash.into(),
        expires_at: expires,
    };
    let of_admin = |username: &str| {
        Some(AdminSession {
            username: username.into(),
            expires_at: expires,
        })
    };

    // 1. No admin at first; the first one is created with its first session.
    assert_eq!(
        repository.admin().expect("read the admin"),
        None,
        "no admin at first"
    );
    assert!(
        repository
            .create_admin(&account, &session("hash-first"))
            .expect("create the admin"),
        "the first admin is created"
    );
    assert_eq!(
        repository.admin().expect("read the admin"),
        Some(account.clone()),
        "the admin reads back as created"
    );
    assert_eq!(
        repository.session("hash-first").expect("read"),
        of_admin("admin"),
        "the first session is stored with the admin"
    );

    // 2. A second admin is refused, with its session, and the first stays.
    let other = AdminAccount {
        id: "account-2".into(),
        username: "other".into(),
        password_hash: "other-hash".into(),
    };
    assert!(
        !repository
            .create_admin(&other, &session("hash-other"))
            .expect("try a second admin"),
        "a second admin is refused"
    );
    assert_eq!(
        repository.admin().expect("read the admin"),
        Some(account.clone())
    );
    assert_eq!(
        repository.session("hash-other").expect("read"),
        None,
        "a refused admin's session isn't stored"
    );

    // 3. Sessions by hash, with their expiry; removed one by one.
    assert!(
        repository
            .add_session(&account.id, &session("hash-a"))
            .expect("add a session")
    );
    assert!(
        repository
            .add_session(&account.id, &session("hash-b"))
            .expect("add another session")
    );
    assert_eq!(
        repository.session("hash-a").expect("read"),
        of_admin("admin")
    );
    assert_eq!(repository.session("unknown").expect("read"), None);
    repository
        .remove_session("hash-a")
        .expect("remove a session");
    assert_eq!(repository.session("hash-a").expect("read"), None, "removed");
    assert_eq!(
        repository.session("hash-b").expect("read"),
        of_admin("admin"),
        "others stay"
    );

    sessions_follow_their_admin(repository, &account, &other);
}

/// Steps 4 to 6 of the admin contract, after the admin `account` was
/// created and `other` refused.
fn sessions_follow_their_admin(
    repository: &dyn AdminRepository,
    account: &AdminAccount,
    other: &AdminAccount,
) {
    let expires = Timestamp::from_millis(2_000_000_000_000);
    let session = |hash: &str| NewSession {
        token_hash: hash.into(),
        expires_at: expires,
    };
    let of_admin = |username: &str| {
        Some(AdminSession {
            username: username.into(),
            expires_at: expires,
        })
    };

    // 4. Only the current admin's sessions are stored.
    assert!(
        !repository
            .add_session(&other.id, &session("hash-stranger"))
            .expect("add a session for another admin"),
        "a session for an admin that doesn't exist is refused"
    );
    assert_eq!(repository.session("hash-stranger").expect("read"), None);

    // 5. Removing the admin ends every session; a new admin can follow.
    repository.remove_admin().expect("remove the admin");
    assert_eq!(
        repository.admin().expect("read the admin"),
        None,
        "admin removed"
    );
    assert_eq!(
        repository.session("hash-b").expect("read"),
        None,
        "sessions end"
    );
    assert!(
        repository
            .create_admin(other, &session("hash-other"))
            .expect("create again"),
        "setup opens again"
    );

    // 6. A session the removed admin's login stores late never works for
    //    the new admin.
    assert!(
        !repository
            .add_session(&account.id, &session("hash-late"))
            .expect("add a late session"),
        "a removed admin's session is refused"
    );
    assert_eq!(repository.session("hash-late").expect("read"), None);
    assert_eq!(
        repository.session("hash-other").expect("read"),
        of_admin("other")
    );
}

/// What every [`SecretStore`] must do (spec: secrets). Encryption itself
/// is checked by the adapter's own tests.
pub fn secret_store_contract(store: &dyn SecretStore) {
    let name = SecretName::MusicAssistantToken;
    let read = |what: &str| {
        store
            .get(name)
            .unwrap_or_else(|error| panic!("{what}: {error}"))
    };

    // 1. Nothing is set at first.
    assert_eq!(read("read an empty store"), SecretValue::NotSet);

    // 2. A stored secret comes back as stored.
    let first = Secret::new("example-token-1234567890");
    store.put(name, &first).expect("store a secret");
    assert_eq!(read("read the stored secret"), SecretValue::Set(first));

    // 3. Storing again replaces it.
    let second = Secret::new("example-token-0987654321");
    store.put(name, &second).expect("replace the secret");
    assert_eq!(read("read the replaced secret"), SecretValue::Set(second));

    // 4. Removing it leaves nothing, and removing again is fine.
    store.remove(name).expect("remove the secret");
    assert_eq!(read("read after removing"), SecretValue::NotSet);
    store.remove(name).expect("remove a secret that isn't set");

    // 5. A secret of any length and with any characters survives.
    let unusual = Secret::new("é ünïcode, spaces and \"quotes\" ".repeat(40));
    store.put(name, &unusual).expect("store a long secret");
    assert_eq!(read("read the long secret"), SecretValue::Set(unusual));
    store.remove(name).expect("clean up");
}

/// What every [`AgentTokenRepository`] must do (spec: plug, "The agent
/// token"): nothing at first, then one token's hash, replaced by the next.
pub fn agent_token_repository_contract(repository: &dyn AgentTokenRepository) {
    assert_eq!(
        repository.agent_token().expect("read an empty repository"),
        None,
        "no agent token at first"
    );
    let first = StoredAgentToken {
        hash: "a".repeat(64),
        created_at: Timestamp::from_millis(1_000),
    };
    repository
        .replace_agent_token(&first)
        .expect("store a token");
    assert_eq!(repository.agent_token().expect("read it"), Some(first));
    let second = StoredAgentToken {
        hash: "b".repeat(64),
        created_at: Timestamp::from_millis(2_000),
    };
    repository.replace_agent_token(&second).expect("replace it");
    assert_eq!(
        repository.agent_token().expect("read the replacement"),
        Some(second),
        "one token at a time"
    );
}
