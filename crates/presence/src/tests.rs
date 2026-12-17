use super::*;
use crate::standin::{Mode, Standin};
use std::sync::atomic::{AtomicU32, Ordering};

fn name(tag: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let unique = format!("sb4-presence-{}-{tag}-{n}", std::process::id());
    if cfg!(windows) { unique } else { std::env::temp_dir().join(unique).to_string_lossy().into_owned() }
}

fn fast() -> Timing {
    Timing { gap: Duration::from_millis(300), retry: Duration::from_millis(100) }
}

fn activity(details: &str, state: &str) -> Activity {
    Activity { details: details.into(), state: state.into(), started: 1_700_000_000 }
}

fn sets(s: &Standin) -> Vec<String> {
    s.commands().into_iter().filter(|j| j.contains("SET_ACTIVITY")).collect()
}

#[test]
fn the_handshake_and_the_activity_are_as_discord_documents_them() {
    let n = name("a");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("12345", Some(n), fast()).unwrap();
    presence.set(Some(activity("Starship Mario", "242 stars, 4 lives")));
    assert!(standin.wait(5.0, |g| g.len() >= 2));
    let frames = standin.frames();
    assert_eq!(frames[0].opcode, frame::HANDSHAKE);
    assert_eq!(frames[0].json, "{\"v\":1,\"client_id\":\"12345\"}");
    assert_eq!(frames[1].opcode, frame::FRAME);
    let json = &frames[1].json;
    assert!(json.contains("\"cmd\":\"SET_ACTIVITY\""), "{json}");
    assert!(json.contains(&format!("\"pid\":{}", std::process::id())), "{json}");
    assert!(json.contains("\"details\":\"Starship Mario\""), "{json}");
    assert!(json.contains("\"state\":\"242 stars, 4 lives\""), "{json}");
    assert!(json.contains("\"timestamps\":{\"start\":1700000000}"), "{json}");
    assert!(json.contains("\"large_image\":\"game\""), "{json}");
    assert!(json.contains("\"type\":0"), "{json}");
}

#[test]
fn only_the_newest_of_quick_changes_is_sent_and_updates_keep_their_gap() {
    let n = name("b");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    presence.set(Some(activity("one", "")));
    assert!(standin.wait(5.0, |_| !sets(&standin).is_empty()));
    for k in 2..8 {
        presence.set(Some(activity(&format!("v{k}"), "")));
    }
    assert!(standin.wait(5.0, |_| sets(&standin).len() >= 2));
    std::thread::sleep(Duration::from_millis(700));
    let sent = sets(&standin);
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[1].contains("\"details\":\"v7\""), "{:?}", sent[1]);
}

#[test]
fn the_same_activity_is_not_sent_twice() {
    let n = name("c");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    presence.set(Some(activity("same", "x")));
    assert!(standin.wait(5.0, |_| !sets(&standin).is_empty()));
    presence.set(Some(activity("other", "x")));
    presence.set(Some(activity("same", "x")));
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(sets(&standin).len(), 1);
}

#[test]
fn ending_clears_the_activity_and_says_goodbye() {
    let n = name("d");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    presence.set(Some(activity("level", "1 star, 1 life")));
    assert!(standin.wait(5.0, |_| !sets(&standin).is_empty()));
    let began = Instant::now();
    drop(presence);
    assert!(began.elapsed() < Duration::from_secs(1));
    assert!(standin.wait(2.0, |g| g.last().is_some_and(|f| f.opcode == frame::CLOSE)));
    let sent = sets(&standin);
    assert_eq!(sent.len(), 2);
    assert!(!sent[1].contains("activity\":"), "{}", sent[1]);
}

#[test]
fn a_ping_is_answered_with_the_same_payload() {
    let n = name("e");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    assert!(standin.wait(5.0, |g| !g.is_empty()));
    standin.ping();
    assert!(standin.wait(3.0, |g| g.iter().any(|f| f.opcode == frame::PONG && f.json.contains("ping"))));
    drop(presence);
}

#[test]
fn a_discord_that_restarts_is_found_again_and_given_the_latest() {
    let n = name("f");
    let standin = Standin::start(&n, Mode::Normal);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    presence.set(Some(activity("first", "")));
    assert!(standin.wait(5.0, |_| !sets(&standin).is_empty()));
    standin.kick();
    presence.set(Some(activity("second", "")));
    assert!(standin.wait(8.0, |_| sets(&standin).iter().any(|s| s.contains("second"))));
    assert!(standin.connections() >= 2);
}

#[test]
fn a_discord_that_starts_later_is_found_and_none_at_all_is_quiet() {
    let n = name("g");
    let presence = Presence::start_with("1", Some(n.clone()), fast()).unwrap();
    let began = Instant::now();
    presence.set(Some(activity("early", "")));
    presence.set(None);
    presence.set(Some(activity("later", "")));
    assert!(began.elapsed() < Duration::from_millis(100));
    std::thread::sleep(Duration::from_millis(400));
    let standin = Standin::start(&n, Mode::Normal);
    assert!(standin.wait(8.0, |_| sets(&standin).iter().any(|s| s.contains("later"))));
    assert!(!sets(&standin).iter().any(|s| s.contains("early")));
}

#[test]
fn a_discord_that_hangs_costs_the_game_nothing() {
    let n = name("h");
    let standin = Standin::start(&n, Mode::Hang);
    let presence = Presence::start_with("1", Some(n), fast()).unwrap();
    let began = Instant::now();
    for k in 0..1000 {
        presence.set(Some(activity(&format!("v{k}"), "")));
    }
    assert!(began.elapsed() < Duration::from_millis(200), "{:?}", began.elapsed());
    std::thread::sleep(Duration::from_millis(300));
    let began = Instant::now();
    drop(presence);
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
    drop(standin);
}

#[test]
fn nothing_starts_without_an_application_id() {
    assert!(Presence::start("", None).is_none());
}
