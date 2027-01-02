//! Spec: plug, "The agent token": 32 random bytes in hex, stored only as a
//! SHA-256 hash, one at a time.

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::sync::Arc;

use jukelight_application::testing::contract::agent_token_repository_contract;
use jukelight_application::testing::{FixedClock, InMemoryAgentToken};
use jukelight_application::{AgentTokenRepository, AgentTokens};
use jukelight_domain::Timestamp;

fn tokens() -> (AgentTokens, Arc<InMemoryAgentToken>, Arc<FixedClock>) {
    let repository = Arc::new(InMemoryAgentToken::default());
    let clock = Arc::new(FixedClock::at(1_000_000));
    let tokens = AgentTokens::new(Arc::clone(&repository) as _, Arc::clone(&clock) as _);
    (tokens, repository, clock)
}

#[test]
fn in_memory_agent_token_meets_the_contract() {
    agent_token_repository_contract(&InMemoryAgentToken::default());
}

#[test]
fn no_token_at_first_and_none_works() {
    let (tokens, _, _) = tokens();
    assert_eq!(tokens.status().unwrap(), None);
    assert!(!tokens.check("0".repeat(64).as_str()).unwrap());
}

#[test]
fn a_created_token_is_64_hex_characters_stored_as_its_hash() {
    let (tokens, repository, _) = tokens();
    let (token, created) = tokens.create().unwrap();
    let text = token.expose();
    assert_eq!(text.len(), 64);
    assert!(
        text.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(created, Timestamp::from_millis(1_000_000));
    assert_eq!(tokens.status().unwrap(), Some(created));
    assert!(tokens.check(text).unwrap());
    let stored = repository.agent_token().unwrap().unwrap();
    assert_ne!(stored.hash, text, "only the hash is stored");
    assert_eq!(stored.hash.len(), 64);
}

#[test]
fn a_new_token_replaces_the_old() {
    let (tokens, _, clock) = tokens();
    let (old, _) = tokens.create().unwrap();
    clock.set(2_000_000);
    let (new, created) = tokens.create().unwrap();
    assert_ne!(old, new);
    assert!(
        !tokens.check(old.expose()).unwrap(),
        "the old token no longer works"
    );
    assert!(tokens.check(new.expose()).unwrap());
    assert_eq!(tokens.status().unwrap(), Some(created));
}

#[test]
fn anything_else_is_refused() {
    let (tokens, _, _) = tokens();
    let (token, _) = tokens.create().unwrap();
    for wrong in [
        "",
        "example",
        &token.expose().to_uppercase(),
        &token.expose()[1..],
    ] {
        assert!(!tokens.check(wrong).unwrap(), "{wrong:?}");
    }
}
