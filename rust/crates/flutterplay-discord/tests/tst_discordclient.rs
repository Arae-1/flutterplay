// SPDX-License-Identifier: GPL-3.0-or-later
//! The port of tst_discordclient.cpp. The tests use a fake Discord on Unix sockets in a temporary folder. No real Discord is needed.
mod common;

use common::{FakeDiscord, Mode, WAIT_MS, details_of, eventually_eq, is_clear, wait};
use flutterplay_discord::protocol::{Op, encode_frame};
use flutterplay_discord::{Activity, DiscordClient, State, default_socket_directories};
use std::ffi::OsString;
use std::path::PathBuf;
use tempfile::TempDir;

const ID: &str = "700000000000000001";

fn activity(details: &str) -> Activity {
    Activity {
        details: details.to_owned(),
        large_image: "flutterplay".to_owned(),
        ..Activity::default()
    }
}

fn set_up_client(directories: Vec<PathBuf>) -> DiscordClient {
    let client = DiscordClient::new(directories);
    client.set_retry_delays_ms(vec![60]);
    client.set_handshake_timeout_ms(300);
    client
}

fn fixture() -> (TempDir, DiscordClient) {
    let dir = TempDir::new().unwrap();
    let client = set_up_client(vec![dir.path().to_owned()]);
    (dir, client)
}

async fn state_is(client: &DiscordClient, state: State) {
    eventually_eq(WAIT_MS, || client.state(), state).await;
}

async fn commands_are(server: &FakeDiscord, count: usize) {
    eventually_eq(WAIT_MS, || server.commands().len(), count).await;
}

#[tokio::test]
async fn discord_not_running_is_quiet() {
    let (_dir, client) = fixture();
    client.start(ID);
    state_is(&client, State::NotFound).await;
    wait(250).await; // Several retries. Nothing shall break.
    assert_eq!(client.state(), State::NotFound);
    client.set_activity(Some(activity("Song"))); // Kept for later, no effect now.
    wait(20).await;
    assert_eq!(client.state(), State::NotFound);
}

#[tokio::test]
async fn handshake_has_version_and_id() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    assert_eq!(server.handshakes().len(), 1);
    assert_eq!(server.handshakes()[0]["v"].as_i64(), Some(1));
    assert_eq!(server.handshakes()[0]["client_id"].as_str(), Some(ID));
    assert_eq!(server.frames()[0].op, Op::Handshake);
}

#[tokio::test]
async fn connects_when_discord_starts_later() {
    let (dir, client) = fixture();
    client.start(ID);
    state_is(&client, State::NotFound).await;
    wait(100).await;
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    state_is(&client, State::Connected).await;
    assert_eq!(server.connection_count(), 1);
}

#[tokio::test]
async fn drops_and_reconnects_and_sends_the_activity_again() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    client.set_activity(Some(activity("Song")));
    commands_are(&server, 1).await;
    server.drop_clients();
    eventually_eq(WAIT_MS, || server.connection_count(), 2).await;
    state_is(&client, State::Connected).await;
    // A new connection starts with no activity, so the client sends it again.
    commands_are(&server, 2).await;
    assert_eq!(details_of(server.commands().last().unwrap()), "Song");
}

#[tokio::test]
async fn discord_that_closes_for_good_keeps_the_client_searching() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    server.shut_down();
    state_is(&client, State::NotFound).await;
    wait(200).await;
    assert_eq!(client.state(), State::NotFound);
}

#[tokio::test]
async fn invalid_id_is_rejected() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.set_mode(Mode::Reject);
    server.listen();
    client.start(ID);
    state_is(&client, State::Rejected).await;
}

#[tokio::test]
async fn silent_discord_times_out() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.set_mode(Mode::Silent);
    server.listen();
    client.start(ID);
    state_is(&client, State::NotFound).await;
    assert!(server.connection_count() >= 1);
}

#[tokio::test]
async fn stale_socket_file_is_skipped() {
    // discord-ipc-0 is a plain file (a stale socket). The live socket is discord-ipc-1.
    let (dir, client) = fixture();
    std::fs::write(dir.path().join("discord-ipc-0"), b"").unwrap();
    let mut server = FakeDiscord::numbered(dir.path(), 1);
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
}

#[tokio::test]
async fn searches_the_folder_of_a_sandbox() {
    let dir = TempDir::new().unwrap();
    let sandbox = TempDir::new().unwrap();
    let inside = sandbox.path().join("app/com.discordapp.Discord");
    std::fs::create_dir_all(&inside).unwrap();
    let mut server = FakeDiscord::new(&inside);
    server.listen();
    let client = set_up_client(vec![
        dir.path().to_owned(),
        sandbox.path().to_owned(),
        inside.clone(),
    ]);
    client.start(ID);
    state_is(&client, State::Connected).await;
}

#[test]
fn default_folders_follow_the_order_of_discord() {
    let directories = default_socket_directories(|name| match name {
        "XDG_RUNTIME_DIR" => Some(OsString::from("/run/user/4242")),
        "TMPDIR" => Some(OsString::from("/var/tmp/x")),
        _ => None,
    });
    assert!(directories.len() >= 5);
    assert_eq!(directories[0], PathBuf::from("/run/user/4242"));
    assert_eq!(
        directories[1],
        PathBuf::from("/run/user/4242/app/com.discordapp.Discord")
    );
    assert_eq!(directories[2], PathBuf::from("/run/user/4242/snap.discord"));
    assert_eq!(directories[3], PathBuf::from("/var/tmp/x"));
    assert_eq!(directories.last().unwrap(), &PathBuf::from("/tmp"));
}

#[tokio::test]
async fn activity_goes_out_once_and_the_same_activity_is_not_sent_again() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    client.set_activity(Some(activity("One")));
    commands_are(&server, 1).await;
    client.set_activity(Some(activity("One")));
    wait(100).await;
    assert_eq!(server.commands().len(), 1);
    client.set_activity(Some(activity("Two")));
    commands_are(&server, 2).await;
    let first = server.commands().remove(0);
    assert!(first["args"]["pid"].as_i64().unwrap() > 0);
    assert_eq!(first["cmd"].as_str(), Some("SET_ACTIVITY"));
    assert!(!first["nonce"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn activity_from_before_the_connection_goes_out_on_ready() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    server.set_mode(Mode::Silent);
    client.set_handshake_timeout_ms(5000);
    client.start(ID);
    client.set_activity(Some(activity("Early")));
    eventually_eq(WAIT_MS, || server.frames().len(), 1).await; // The handshake is here.
    assert_eq!(client.state(), State::Connecting);
    assert!(server.commands().is_empty());
    server.send_to_clients(Op::Frame, common::READY.as_bytes());
    state_is(&client, State::Connected).await;
    commands_are(&server, 1).await;
    assert_eq!(details_of(&server.commands()[0]), "Early");
}

#[tokio::test]
async fn burst_of_updates_stays_inside_the_rate_limit_and_the_last_one_wins() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.set_rate_limit(2, 400);
    client.start(ID);
    state_is(&client, State::Connected).await;
    for i in 0..20 {
        client.set_activity(Some(activity(&format!("Seek {i}"))));
    }
    eventually_eq(1000, || server.commands().len(), 2).await;
    // Inside the window of 400 ms the client sent no third message.
    wait(150).await;
    assert_eq!(server.commands().len(), 2);
    // After the window the newest activity goes out, and nothing in between.
    eventually_eq(1500, || server.commands().len(), 3).await;
    assert_eq!(details_of(server.commands().last().unwrap()), "Seek 19");
    wait(500).await;
    assert_eq!(server.commands().len(), 3);
}

#[tokio::test]
async fn default_rate_limit_is_five_in_twenty_seconds() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    for i in 0..12 {
        client.set_activity(Some(activity(&format!("Song {i}"))));
        wait(20).await;
    }
    wait(100).await;
    assert_eq!(server.commands().len(), 5);
}

#[tokio::test]
async fn stop_clears_the_activity_and_closes_the_connection() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    client.set_activity(Some(activity("Song")));
    commands_are(&server, 1).await;
    client.stop().await;
    assert_eq!(client.state(), State::Stopped);
    commands_are(&server, 2).await;
    assert!(is_clear(server.commands().last().unwrap()));
    wait(200).await;
    assert_eq!(server.connection_count(), 1); // No new attempt after the stop.
}

#[tokio::test]
async fn stop_clears_also_inside_the_rate_limit() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.set_rate_limit(1, 60_000);
    client.start(ID);
    client.set_activity(Some(activity("Song")));
    commands_are(&server, 1).await;
    client.set_activity(Some(activity("Other")));
    client.stop().await;
    commands_are(&server, 2).await;
    assert!(is_clear(server.commands().last().unwrap()));
}

#[tokio::test]
async fn stop_with_nothing_shown_sends_nothing() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    client.stop().await;
    wait(100).await;
    assert!(server.commands().is_empty());
}

#[tokio::test]
async fn clearing_the_activity_after_a_song_sends_the_clear() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    client.set_activity(Some(activity("Song")));
    commands_are(&server, 1).await;
    client.set_activity(None);
    commands_are(&server, 2).await;
    assert!(is_clear(server.commands().last().unwrap()));
    client.set_activity(None);
    wait(100).await;
    assert_eq!(server.commands().len(), 2);
}

#[tokio::test]
async fn stopped_client_never_connects() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.set_activity(Some(activity("Song")));
    wait(200).await;
    assert_eq!(client.state(), State::Stopped);
    assert_eq!(server.connection_count(), 0);
    client.start(ID);
    state_is(&client, State::Connected).await;
    client.stop().await;
    let seen = server.connection_count();
    wait(200).await;
    assert_eq!(server.connection_count(), seen);
}

#[tokio::test]
async fn another_id_restarts_the_connection() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    client.start(ID); // The same ID: no new connection.
    wait(100).await;
    assert_eq!(server.connection_count(), 1);
    client.start("700000000000000002");
    eventually_eq(WAIT_MS, || server.handshakes().len(), 2).await;
    assert_eq!(
        server.handshakes().last().unwrap()["client_id"].as_str(),
        Some("700000000000000002")
    );
    state_is(&client, State::Connected).await;
}

#[tokio::test]
async fn ping_is_answered_with_pong_and_the_same_payload() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    server.send_to_clients(Op::Ping, b"12345");
    eventually_eq(WAIT_MS, || server.count_of(Op::Pong), 1).await;
    for frame in server.frames() {
        if frame.op == Op::Pong {
            assert_eq!(frame.payload, b"12345");
        }
    }
}

#[tokio::test]
async fn error_answer_keeps_the_connection() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.answer_commands_with_error(true);
    server.listen();
    client.start(ID);
    client.set_activity(Some(activity("One")));
    commands_are(&server, 1).await;
    wait(100).await;
    assert_eq!(client.state(), State::Connected);
    client.set_activity(Some(activity("Two")));
    commands_are(&server, 2).await;
    assert_eq!(server.connection_count(), 1);
}

#[tokio::test]
async fn bad_frame_drops_the_connection_and_the_client_comes_back() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    client.start(ID);
    state_is(&client, State::Connected).await;
    server.send_raw(&[0x09, 0, 0, 0, 0, 0, 0, 0]);
    eventually_eq(WAIT_MS, || server.connection_count(), 2).await;
    state_is(&client, State::Connected).await;
}

#[tokio::test]
async fn frame_in_pieces_is_accepted() {
    let (dir, client) = fixture();
    let mut server = FakeDiscord::new(dir.path());
    server.set_mode(Mode::Silent);
    server.listen();
    client.set_handshake_timeout_ms(5000);
    client.start(ID);
    eventually_eq(WAIT_MS, || server.connection_count(), 1).await;
    eventually_eq(WAIT_MS, || server.frames().len(), 1).await;
    let ready = encode_frame(Op::Frame, common::READY.as_bytes());
    server.send_raw(&ready[..5]);
    wait(50).await;
    assert_eq!(client.state(), State::Connecting);
    server.send_raw(&ready[5..25]);
    wait(50).await;
    assert_eq!(client.state(), State::Connecting);
    server.send_raw(&ready[25..]);
    state_is(&client, State::Connected).await;
}

#[tokio::test]
async fn retry_delay_grows_and_stays_at_the_last_value() {
    let (dir, client) = fixture();
    client.set_retry_delays_ms(vec![40, 80]);
    client.start(ID);
    wait(400).await;
    assert_eq!(client.state(), State::NotFound);
    let mut server = FakeDiscord::new(dir.path());
    server.listen();
    eventually_eq(1000, || client.state(), State::Connected).await;
}
