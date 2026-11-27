// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_groupsession.cpp`.
#![allow(clippy::type_complexity)]

use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_group::log::set_log_sink;
use flutterplay_group::{
    Command, CommandKind, CommandMessage, CommandResult, GroupGuestTransport, GroupHostTransport,
    GroupMode, GroupSessionHost, GroupSessionHostConfig, GroupSessionMember, GroupState,
    GuestTransportConfig, HOST_MEMBER_ID, HostSender, HostSessionEvent, HostTransportConfig,
    MemberInfo, MemberSender, MemberSessionEvent, Notice, NoticeAction, Placement, Playback, Probe,
    ProbeSample, QueueItem, RepeatMode, ResultMessage, SessionHostLink, SessionMemberLink,
    Snapshot, SongInfo, Suggestion, SuggestionEnd, TRANSPORT_DEBOUNCE_NS, decode_command,
    decode_hello, decode_logged, decode_notice, decode_playback, decode_probe, decode_result,
    decode_snapshot, encode_command, encode_hello, encode_probe, encode_result, encode_snapshot,
    limits,
};
use flutterplay_group_discovery::MAX_NAME_BYTES;
use flutterplay_group_sync::testing::clock::ManualClock;
use flutterplay_group_wire::Text;
use flutterplay_group_wire::frames::MessageType;
use tokio::sync::mpsc;
use tokio::time::timeout;

static LOG_LOCK: Mutex<()> = Mutex::new(());

struct LogCapture {
    lines: Arc<Mutex<Vec<String>>>,
    previous: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl LogCapture {
    fn new() -> Self {
        let guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = Arc::new(Mutex::new(Vec::new()));
        let lines_ref = Arc::clone(&lines);
        let previous = set_log_sink(Some(Arc::new(move |msg| {
            lines_ref
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(msg.to_owned());
        })));
        Self {
            lines,
            previous,
            _guard: guard,
        }
    }

    fn text(&self) -> String {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .join("\n")
    }
}

impl Drop for LogCapture {
    fn drop(&mut self) {
        set_log_sink(self.previous.take());
    }
}

fn song(id: &str) -> SongInfo {
    SongInfo {
        song_id: Text::from(id),
        title: Text::from(format!("Title {id}").as_str()),
        artist: Text::from(format!("Artist {id}").as_str()),
        album: Text::from(format!("Album {id}").as_str()),
        duration_ms: 0,
    }
}

fn command(kind: CommandKind) -> Command {
    Command {
        kind,
        ..Command::default()
    }
}

fn add(id: &str, placement: Placement, target_id: u64) -> Command {
    Command {
        kind: CommandKind::Add,
        song: song(id),
        placement,
        target_id,
        ..Command::default()
    }
}

fn add_end(id: &str) -> Command {
    add(id, Placement::End, 0)
}

fn with_id(kind: CommandKind, id: u64) -> Command {
    Command {
        kind,
        id,
        ..Command::default()
    }
}

fn mv(id: u64, placement: Placement, target_id: u64) -> Command {
    Command {
        kind: CommandKind::Move,
        id,
        placement,
        target_id,
        ..Command::default()
    }
}

fn accept(id: u64, placement: Placement) -> Command {
    Command {
        kind: CommandKind::Accept,
        id,
        placement,
        ..Command::default()
    }
}

fn set_mode(mode: GroupMode) -> Command {
    Command {
        kind: CommandKind::SetMode,
        mode,
        ..Command::default()
    }
}

fn seek(ns: i64) -> Command {
    Command {
        kind: CommandKind::Seek,
        position_ns: ns,
        ..Command::default()
    }
}

fn suggest(id: &str) -> Command {
    Command {
        kind: CommandKind::Suggest,
        song: song(id),
        ..Command::default()
    }
}

#[derive(Clone)]
struct Packet {
    to_host: bool,
    peer: u32,
    msg_type: u8,
    payload: Vec<u8>,
}

struct SharedQueue {
    packets: VecDeque<Packet>,
    probes_sent: usize,
}

struct NetHostSender {
    queue: Arc<Mutex<SharedQueue>>,
}

impl HostSender for NetHostSender {
    fn send(&self, member: u32, msg_type: u8, payload: Vec<u8>) {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if msg_type == MessageType::Probe as u8 {
            q.probes_sent += 1;
        }
        q.packets.push_back(Packet {
            to_host: false,
            peer: member,
            msg_type,
            payload,
        });
    }
}

struct NetPeerSender {
    id: u32,
    queue: Arc<Mutex<SharedQueue>>,
}

impl MemberSender for NetPeerSender {
    fn send(&self, msg_type: u8, payload: Vec<u8>) -> bool {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.packets.push_back(Packet {
            to_host: true,
            peer: self.id,
            msg_type,
            payload,
        });
        true
    }
}

struct Peer {
    _id: u32,
    member: GroupSessionMember,
    events: Vec<MemberSessionEvent>,
    probes: Vec<Vec<ProbeSample>>,
}

struct Outcome {
    result: CommandResult,
    winner: String,
}

struct Net {
    clock: ManualClock,
    host: GroupSessionHost<ManualClock>,
    host_events: Vec<HostSessionEvent>,
    peers: BTreeMap<u32, Peer>,
    queue: Arc<Mutex<SharedQueue>>,
    drop_type: Option<u8>,
    sampler_slot: Arc<Mutex<Option<Box<dyn FnMut(usize) -> Vec<SongInfo> + Send>>>>,
    next_id: u32,
}

impl Net {
    fn new(mode: GroupMode) -> Self {
        let queue = Arc::new(Mutex::new(SharedQueue {
            packets: VecDeque::new(),
            probes_sent: 0,
        }));
        let clock = ManualClock::new();
        let sampler_slot: Arc<Mutex<Option<Box<dyn FnMut(usize) -> Vec<SongInfo> + Send>>>> =
            Arc::new(Mutex::new(None));
        let sampler_ref = Arc::clone(&sampler_slot);
        let sample_songs = Arc::new(move |count: usize| -> Vec<SongInfo> {
            let mut guard = sampler_ref.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(f) = guard.as_mut() {
                f(count)
            } else {
                Vec::new()
            }
        });
        let host = GroupSessionHost::new(
            Arc::new(NetHostSender {
                queue: Arc::clone(&queue),
            }),
            GroupSessionHostConfig {
                mode,
                host_name: "Host".to_owned(),
                clock: clock.clone(),
                sample_songs: Some(sample_songs),
                group_name: "Friday".to_owned(),
            },
        );
        Self {
            clock,
            host,
            host_events: Vec::new(),
            peers: BTreeMap::new(),
            queue,
            drop_type: None,
            sampler_slot,
            next_id: 1,
        }
    }

    fn set_sampler(&self, f: impl FnMut(usize) -> Vec<SongInfo> + Send + 'static) {
        *self.sampler_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
    }

    fn probes_sent(&self) -> usize {
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .probes_sent
    }

    fn join(&mut self, name: &str) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let member = GroupSessionMember::new(
            Arc::new(NetPeerSender {
                id,
                queue: Arc::clone(&self.queue),
            }),
            name,
        );
        self.peers.insert(
            id,
            Peer {
                _id: id,
                member,
                events: Vec::new(),
                probes: Vec::new(),
            },
        );
        self.peers.get(&id).expect("peer").member.start();
        self.pump();
        id
    }

    fn leave(&mut self, id: u32) {
        self.peers.remove(&id);
        self.host.member_disconnected(id);
        self.host_events.extend(self.host.take_events());
        self.pump();
    }

    fn pump(&mut self) {
        loop {
            let packet = {
                let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
                q.packets.pop_front()
            };
            let Some(packet) = packet else {
                break;
            };
            if packet.to_host {
                self.host
                    .handle_message(packet.peer, packet.msg_type, &packet.payload);
                self.host_events.extend(self.host.take_events());
            } else if Some(packet.msg_type) != self.drop_type
                && let Some(peer) = self.peers.get_mut(&packet.peer)
            {
                peer.member.handle_message(packet.msg_type, &packet.payload);
                let evs = peer.member.take_events();
                for ev in &evs {
                    if let MemberSessionEvent::ProbeReceived(samples) = ev {
                        peer.probes.push(samples.clone());
                    }
                }
                peer.events.extend(evs);
            }
        }
    }

    fn peer(&self, id: u32) -> &Peer {
        self.peers.get(&id).expect("peer exists")
    }

    fn peer_mut(&mut self, id: u32) -> &mut Peer {
        self.peers.get_mut(&id).expect("peer exists")
    }

    fn run(&mut self, peer_id: u32, c: &Command) -> CommandResult {
        self.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
        self.fire(peer_id, c).result
    }

    fn fire(&mut self, peer_id: u32, c: &Command) -> Outcome {
        let before_len = self.peer(peer_id).events.len();
        let req = self.peer_mut(peer_id).member.send_command(c);
        self.pump();
        let finished: Vec<_> = self.peer(peer_id).events[before_len..]
            .iter()
            .filter_map(|ev| match ev {
                MemberSessionEvent::CommandFinished {
                    request_id,
                    result,
                    winner_name,
                } => Some((*request_id, *result, winner_name.to_string_lossy())),
                _ => None,
            })
            .collect();
        if finished.len() != 1 || finished[0].0 != req {
            return Outcome {
                result: CommandResult::NotMember,
                winner: String::new(),
            };
        }
        Outcome {
            result: finished[0].1,
            winner: finished[0].2.clone(),
        }
    }
}

fn ids(state: &GroupState) -> Vec<u64> {
    state.queue.iter().map(|item| item.item_id).collect()
}

fn songs(state: &GroupState) -> Vec<String> {
    state
        .queue
        .iter()
        .map(|item| item.song.song_id.to_string_lossy())
        .collect()
}

#[test]
fn messages_survive_the_encoding() {
    let mut c = add("a", Placement::AfterItem, 9);
    c.position_ns = 5;
    c.flag = true;
    c.repeat = RepeatMode::One;
    c.mode = GroupMode::HostControl;
    let decoded = decode_command(&encode_command(&CommandMessage {
        request_id: 7,
        command: c.clone(),
    }))
    .expect("decodes");
    assert_eq!(decoded.request_id, 7);
    assert_eq!(decoded.command.song, c.song);
    assert_eq!(decoded.command.placement, Placement::AfterItem);
    assert_eq!(decoded.command.target_id, 9);
    assert_eq!(decoded.command.repeat, RepeatMode::One);
    assert_eq!(decoded.command.mode, GroupMode::HostControl);
    assert!(decoded.command.flag);
    assert!(!decoded.command.state_seen);

    let mut guarded = command(CommandKind::Next);
    guarded.state_seen = true;
    guarded.seen_item_id = 77;
    guarded.seen_playing = true;
    let seen = decode_command(&encode_command(&CommandMessage {
        request_id: 8,
        command: guarded,
    }))
    .expect("decodes");
    assert!(seen.command.state_seen);
    assert_eq!(seen.command.seen_item_id, 77);
    assert!(seen.command.seen_playing);

    let lost = decode_result(&encode_result(&ResultMessage {
        request_id: 9,
        result: CommandResult::Stale,
        winner_name: Text::from("Sam"),
    }))
    .expect("decodes");
    assert_eq!(lost.result, CommandResult::Stale);
    assert_eq!(lost.winner_name, Text::from("Sam"));
    for code in [CommandResult::PlayWins, CommandResult::SeekTaken] {
        assert_eq!(
            decode_result(&encode_result(&ResultMessage {
                request_id: 1,
                result: code,
                winner_name: Text::null(),
            }))
            .expect("decodes")
            .result,
            code
        );
    }

    let snapshot = Snapshot {
        state: GroupState {
            group_name: Text::from("Friday"),
            mode: GroupMode::HostControl,
            version: 12,
            queue: vec![QueueItem {
                item_id: 1,
                song: song("a"),
                added_by: Text::from("Sam"),
            }],
            current_item_id: 1,
            playing: true,
            position_ns: 123_456_789_012,
            shuffle: true,
            repeat: RepeatMode::All,
            upcoming_item_id: 0,
            advanced: false,
            members: vec![
                MemberInfo {
                    member_id: 0,
                    name: Text::from("Host"),
                },
                MemberInfo {
                    member_id: 3,
                    name: Text::from("Sam"),
                },
            ],
            suggestions: vec![Suggestion {
                suggestion_id: 4,
                member_id: 3,
                member_name: Text::from("Sam"),
                song: song("b"),
            }],
        },
        self_id: 3,
        self_name: Text::from("Sam"),
    };
    let back = decode_snapshot(&encode_snapshot(&snapshot)).expect("decodes");
    assert_eq!(back.state, snapshot.state);
    assert_eq!(back.self_id, 3);
    assert_eq!(back.self_name, Text::from("Sam"));

    let notice = decode_notice(&flutterplay_group::encode_notice(&Notice {
        member_name: Text::from("Sam"),
        action: NoticeAction::Seek,
    }))
    .expect("decodes");
    assert_eq!(notice.action, NoticeAction::Seek);
    assert!(
        decode_playback(&flutterplay_group::encode_playback(&Playback {
            version: 3,
            current_item_id: 1,
            playing: true,
            position_ns: 5,
            shuffle: false,
            repeat: RepeatMode::One,
            upcoming_item_id: 0,
            advanced: false,
        }))
        .is_ok()
    );
    assert!(
        decode_result(&encode_result(&ResultMessage {
            request_id: 1,
            result: CommandResult::ItemGone,
            winner_name: Text::null(),
        }))
        .is_ok()
    );
}

#[test]
fn a_group_name_with_forbidden_characters_or_too_long_is_rejected() {
    let log = LogCapture::new();
    let bad = [
        "Fri\nday".to_owned(),
        "Fri\x01day".to_owned(),
        "Fri\u{200B}day".to_owned(),
        " Friday".to_owned(),
        "x".repeat(limits::MAX_GROUP_NAME_UNITS + 1),
        "\u{00E9}".repeat(MAX_NAME_BYTES / 2 + 1),
    ];
    for name in &bad {
        let mut snapshot = Snapshot::default();
        snapshot.state.group_name = Text::from(name.as_str());
        assert!(
            decode_logged("Snapshot", &encode_snapshot(&snapshot), decode_snapshot).is_none(),
            "{name}"
        );
    }
    let text = log.text();
    assert!(
        text.contains("the name of the group has characters that are not allowed"),
        "{text}"
    );
    assert!(text.contains("a text is longer than the limit"), "{text}");

    let mut good = Snapshot::default();
    good.state.group_name = Text::from("Friday \u{00E9}");
    assert!(decode_snapshot(&encode_snapshot(&good)).is_ok());
}

#[test]
fn the_host_cleans_the_group_name_and_keeps_it_apart_from_the_host_name() {
    let net = Net::new(GroupMode::Equal);
    assert_eq!(net.host.state().group_name, Text::from("Friday"));

    struct DummySender;
    impl HostSender for DummySender {
        fn send(&self, _: u32, _: u8, _: Vec<u8>) {}
    }
    let host = GroupSessionHost::new(
        Arc::new(DummySender),
        GroupSessionHostConfig {
            mode: GroupMode::Equal,
            host_name: "Alex".to_owned(),
            clock: ManualClock::new(),
            sample_songs: None,
            group_name: " Fri\nday ".to_owned(),
        },
    );
    assert_eq!(host.state().group_name, Text::from("Friday"));
    assert_eq!(host.state().members[0].name, Text::from("Alex"));
}

#[test]
fn a_message_that_cannot_be_read_is_logged_with_its_kind_and_the_problem() {
    let log = LogCapture::new();

    let mut long_title = Snapshot::default();
    let mut item = QueueItem {
        item_id: 1,
        song: song("a"),
        added_by: Text::null(),
    };
    item.song.title = Text::from("x".repeat(limits::MAX_TEXT_CHARS + 1).as_str());
    long_title.state.queue.push(item);
    assert!(decode_logged("Snapshot", &encode_snapshot(&long_title), decode_snapshot).is_none());
    assert!(log.text().contains(
        "A message of the kind Snapshot cannot be read: a text is longer than the limit (at byte "
    ));

    let mut bad_length = Snapshot::default();
    let mut item2 = QueueItem {
        item_id: 1,
        song: song("a"),
        added_by: Text::null(),
    };
    item2.song.duration_ms = limits::MAX_SONG_DURATION_MS + 1;
    bad_length.state.queue.push(item2);
    assert!(decode_logged("Snapshot", &encode_snapshot(&bad_length), decode_snapshot).is_none());
    assert!(
        log.text()
            .contains("the length of a song is outside the limits")
    );

    let result = encode_result(&ResultMessage {
        request_id: 1,
        result: CommandResult::Stale,
        winner_name: Text::from("Sam"),
    });
    assert!(decode_logged("Result", &result[..result.len() - 1], decode_result).is_none());
    assert!(
        log.text()
            .contains("A message of the kind Result cannot be read: the data ends too early")
    );
    let mut extra = result;
    extra.push(b'x');
    assert!(decode_logged("Result", &extra, decode_result).is_none());
    assert!(log.text().contains("1 bytes are left after the last field"));
}

#[test]
fn the_length_of_a_song_survives_the_encoding_and_has_limits() {
    let mut with_length = song("a");
    with_length.duration_ms = 200_440;
    let mut cmd = add_end("a");
    cmd.song = with_length;
    let back = decode_command(&encode_command(&CommandMessage {
        request_id: 1,
        command: cmd.clone(),
    }))
    .expect("decodes");
    assert_eq!(back.command.song.duration_ms, 200_440);

    for wrong in [-1, limits::MAX_SONG_DURATION_MS + 1] {
        cmd.song.duration_ms = wrong;
        assert!(!cmd.song.is_valid());
        assert!(
            decode_command(&encode_command(&CommandMessage {
                request_id: 1,
                command: cmd.clone(),
            }))
            .is_err()
        );
    }
    cmd.song.duration_ms = limits::MAX_SONG_DURATION_MS;
    assert!(cmd.song.is_valid());
    assert!(
        decode_command(&encode_command(&CommandMessage {
            request_id: 1,
            command: cmd.clone(),
        }))
        .is_ok()
    );

    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    cmd.song.duration_ms = 185_000;
    assert_eq!(net.run(sam, &cmd), CommandResult::Ok);
    assert_eq!(
        net.host
            .state()
            .queue
            .last()
            .expect("item")
            .song
            .duration_ms,
        185_000
    );
    assert_eq!(
        net.peer(sam)
            .member
            .state()
            .queue
            .last()
            .expect("item")
            .song
            .duration_ms,
        185_000
    );
}

#[test]
fn probe_survives_the_encoding_and_has_limits() {
    let probe = Probe {
        samples: vec![
            ProbeSample {
                song_id: Text::from("a"),
                title: Text::from("Title"),
                artist: Text::from("Artist"),
            },
            ProbeSample {
                song_id: Text::from("b"),
                title: Text::null(),
                artist: Text::null(),
            },
        ],
    };
    let back = decode_probe(&encode_probe(&probe)).expect("decodes");
    assert_eq!(back.samples, probe.samples);
    assert!(decode_probe(&encode_probe(&Probe::default())).is_ok());

    let mut full = Probe::default();
    for i in 0..limits::MAX_PROBE_SAMPLES {
        full.samples.push(ProbeSample {
            song_id: Text::from(i.to_string().as_str()),
            title: Text::null(),
            artist: Text::null(),
        });
    }
    assert!(decode_probe(&encode_probe(&full)).is_ok());
    full.samples.push(ProbeSample {
        song_id: Text::from("x"),
        title: Text::null(),
        artist: Text::null(),
    });
    assert!(decode_probe(&encode_probe(&full)).is_err());

    let good = encode_probe(&probe);
    let mut with_extra = good.clone();
    with_extra.push(b'x');
    assert!(decode_probe(&with_extra).is_err());
    assert!(decode_probe(&good[..good.len() - 1]).is_err());
    assert!(
        decode_probe(&encode_probe(&Probe {
            samples: vec![ProbeSample {
                song_id: Text::from("x".repeat(limits::MAX_SONG_ID_CHARS + 1).as_str()),
                title: Text::null(),
                artist: Text::null(),
            }],
        }))
        .is_err()
    );
    assert!(
        decode_probe(&encode_probe(&Probe {
            samples: vec![ProbeSample {
                song_id: Text::from("a"),
                title: Text::from("x".repeat(limits::MAX_TEXT_CHARS + 1).as_str()),
                artist: Text::null(),
            }],
        }))
        .is_err()
    );
    assert!(
        decode_probe(&encode_probe(&Probe {
            samples: vec![ProbeSample {
                song_id: Text::from("a"),
                title: Text::null(),
                artist: Text::from("x".repeat(limits::MAX_TEXT_CHARS + 1).as_str()),
            }],
        }))
        .is_err()
    );
}

#[test]
fn probe_takes_songs_of_the_queue_first() {
    let mut net = Net::new(GroupMode::Equal);
    net.set_sampler(|count| (0..count).map(|i| song(&format!("lib{i}"))).collect());
    assert_eq!(
        net.host.apply_command(HOST_MEMBER_ID, &add_end("q1")).0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host.apply_command(HOST_MEMBER_ID, &add_end("q2")).0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host.apply_command(HOST_MEMBER_ID, &add_end("q1")).0,
        CommandResult::Ok
    );
    let sam = net.join("Sam");
    assert_eq!(net.peer(sam).probes.len(), 1);
    let probed: Vec<String> = net.peer(sam).probes[0]
        .iter()
        .map(|s| s.song_id.to_string_lossy())
        .collect();
    assert_eq!(probed, vec!["q1", "q2", "lib0", "lib1", "lib2"]);
    assert_eq!(net.peer(sam).probes[0][0].title, song("q1").title);
}

#[test]
fn probe_asks_the_library_only_for_the_missing_songs() {
    let mut net = Net::new(GroupMode::Equal);
    let asked = Arc::new(Mutex::new(-1i32));
    let asked_ref = Arc::clone(&asked);
    net.set_sampler(move |count| {
        *asked_ref.lock().unwrap_or_else(|e| e.into_inner()) = count as i32;
        Vec::new()
    });
    for i in 0..8 {
        net.host
            .apply_command(HOST_MEMBER_ID, &add_end(&format!("q{i}")));
    }
    let sam = net.join("Sam");
    assert_eq!(*asked.lock().unwrap_or_else(|e| e.into_inner()), -1);
    assert_eq!(net.peer(sam).probes[0].len(), limits::MAX_PROBE_SAMPLES);
}

#[test]
fn probe_is_not_sent_without_songs() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    assert_eq!(net.probes_sent(), 0);
    assert!(net.peer(sam).probes.is_empty());

    net.set_sampler(|_| Vec::new());
    let kim = net.join("Kim");
    assert_eq!(net.probes_sent(), 0);
    assert!(net.peer(kim).member.is_joined());
}

#[test]
fn probe_skips_invalid_and_repeated_library_songs() {
    let mut net = Net::new(GroupMode::Equal);
    net.set_sampler(|_| vec![SongInfo::default(), song("a"), song("a")]);
    let sam = net.join("Sam");
    assert_eq!(net.peer(sam).probes[0].len(), 1);
    assert_eq!(net.peer(sam).probes[0][0].song_id, Text::from("a"));
}

#[test]
fn bad_payloads_are_rejected() {
    let good = encode_command(&CommandMessage {
        request_id: 1,
        command: add_end("a"),
    });
    assert!(decode_command(&good).is_ok());
    let mut extra = good.clone();
    extra.push(b'x');
    assert!(decode_command(&extra).is_err());
    assert!(decode_command(&good[..good.len() - 1]).is_err());
    assert!(decode_command(&[]).is_err());
    assert!(decode_command(&vec![0xff; 5000]).is_err());

    let mut too_long = add_end("a");
    too_long.song.title = Text::from("x".repeat(limits::MAX_TEXT_CHARS + 1).as_str());
    assert!(
        decode_command(&encode_command(&CommandMessage {
            request_id: 1,
            command: too_long,
        }))
        .is_err()
    );

    let mut bad_kind = encode_command(&CommandMessage {
        request_id: 1,
        command: command(CommandKind::Play),
    });
    bad_kind[4] = 200;
    assert!(decode_command(&bad_kind).is_err());

    let mut snapshot = Snapshot::default();
    for i in 0..=limits::MAX_QUEUE_ITEMS {
        snapshot.state.queue.push(QueueItem {
            item_id: (i + 1) as u64,
            song: song("a"),
            added_by: Text::null(),
        });
    }
    assert!(decode_snapshot(&encode_snapshot(&snapshot)).is_err());
    assert!(
        decode_hello(&encode_hello(&flutterplay_group::Hello {
            name: Text::from("x".repeat(100).as_str()),
        }))
        .is_err()
    );

    let result = encode_result(&ResultMessage {
        request_id: 1,
        result: CommandResult::Stale,
        winner_name: Text::from("Sam"),
    });
    assert!(decode_result(&result).is_ok());
    let mut extra_res = result.clone();
    extra_res.push(b'x');
    assert!(decode_result(&extra_res).is_err());
    assert!(decode_result(&result[..result.len() - 1]).is_err());
    assert!(
        decode_result(&encode_result(&ResultMessage {
            request_id: 1,
            result: CommandResult::Stale,
            winner_name: Text::from("x".repeat(100).as_str()),
        }))
        .is_err()
    );
    let mut bad_result = encode_result(&ResultMessage {
        request_id: 1,
        result: CommandResult::Ok,
        winner_name: Text::null(),
    });
    bad_result[4] = 13;
    assert!(decode_result(&bad_result).is_err());
}

#[test]
fn snapshot_of_a_late_joiner_equals_the_host_state() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    assert!(net.peer(sam).member.is_joined());
    for id in ["a", "b", "c"] {
        assert_eq!(net.run(sam, &add_end(id)), CommandResult::Ok);
    }
    let second_id = net.host.state().queue[1].item_id;
    assert_eq!(
        net.run(sam, &with_id(CommandKind::PlayItem, second_id)),
        CommandResult::Ok
    );
    assert_eq!(net.run(sam, &seek(42_000_000_000)), CommandResult::Ok);
    net.host.report_position(43_000_000_000);
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::SetShuffle));
    let mut repeat = command(CommandKind::SetRepeat);
    repeat.repeat = RepeatMode::All;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    net.pump();

    let late = net.join("Late");
    net.pump();
    assert_eq!(net.peer(late).member.state().queue, net.host.state().queue);
    assert_eq!(
        net.peer(late).member.state().current_item_id,
        net.host.state().current_item_id
    );
    assert_eq!(net.peer(late).member.state().position_ns, 43_000_000_000);
    assert_eq!(net.peer(late).member.state().repeat, RepeatMode::All);
    assert_eq!(
        net.peer(late).member.state().members,
        net.host.state().members
    );
    assert_eq!(
        net.peer(late).member.state().version,
        net.host.state().version
    );
    assert_eq!(net.peer(late).member.state(), net.host.state());
    assert_eq!(
        net.peer(sam).member.state().members,
        net.host.state().members
    );
    assert_eq!(net.peer(sam).member.state().queue, net.host.state().queue);
    assert_eq!(net.peer(late).member.self_name(), &Text::from("Late"));
    assert_eq!(
        net.peer(late).member.state().group_name,
        Text::from("Friday")
    );
    assert_eq!(
        net.peer(sam).member.state().group_name,
        Text::from("Friday")
    );
    assert_eq!(net.host.state().members[0].name, Text::from("Host"));
    assert_eq!(net.peer(late).member.self_id(), late);
}

#[test]
fn versions_rise_by_one_and_members_follow() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    let mut version = net.host.state().version;
    let check_step = |net: &Net, version: &mut u64, expected: u64| {
        *version += expected;
        assert_eq!(net.host.state().version, *version);
        assert_eq!(net.peer(sam).member.state().version, *version);
        assert_eq!(net.peer(kim).member.state().version, *version);
        assert_eq!(net.peer(sam).member.state(), net.peer(kim).member.state());
    };

    assert_eq!(net.run(sam, &add_end("a")), CommandResult::Ok);
    check_step(&net, &mut version, 1);
    assert_eq!(net.run(kim, &add_end("b")), CommandResult::Ok);
    check_step(&net, &mut version, 1);
    let second = net.host.state().queue[1].item_id;
    assert_eq!(
        net.run(sam, &mv(second, Placement::Front, 0)),
        CommandResult::Ok
    );
    check_step(&net, &mut version, 1);
    assert_eq!(net.run(kim, &command(CommandKind::Play)), CommandResult::Ok);
    check_step(&net, &mut version, 1);
    let cur = net.host.state().current_item_id;
    assert_eq!(
        net.run(sam, &with_id(CommandKind::Remove, cur)),
        CommandResult::Ok
    );
    check_step(&net, &mut version, 2);
    assert_eq!(
        net.run(sam, &command(CommandKind::Clear)),
        CommandResult::Ok
    );
    check_step(&net, &mut version, 1);
    assert_eq!(net.host.state().members.len(), 3);
    assert!(net.host.state().queue.is_empty());
}

#[test]
fn names_are_unique() {
    let mut net = Net::new(GroupMode::Equal);
    let check = |net: &mut Net, wanted: &str, expected: &str| {
        let id = net.join(wanted);
        assert_eq!(net.peer(id).member.self_name(), &Text::from(expected));
    };
    check(&mut net, "Sam", "Sam");
    check(&mut net, "Sam", "Sam 2");
    check(&mut net, "sam", "sam 3");
    check(&mut net, "host", "host 2");
    check(&mut net, "", "Member");
    check(&mut net, "A\nB\x01", "AB");
    let long = net.join(&"x".repeat(100));
    assert_eq!(
        net.peer(long).member.self_name().len(),
        limits::MAX_NAME_CHARS
    );
}

#[test]
fn second_member_gets_item_gone_in_mode_1() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    for id in ["a", "b", "c"] {
        net.run(sam, &add_end(id));
    }
    let item_b = net.host.state().queue[1].item_id;

    let sam_before = net.peer(sam).events.len();
    let kim_before = net.peer(kim).events.len();
    net.peer_mut(sam)
        .member
        .send_command(&with_id(CommandKind::Remove, item_b));
    net.peer_mut(kim)
        .member
        .send_command(&mv(item_b, Placement::Front, 0));
    net.pump();

    let sam_res = net.peer(sam).events[sam_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished { result, .. } => Some(*result),
            _ => None,
        })
        .expect("sam result");
    let kim_res = net.peer(kim).events[kim_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished { result, .. } => Some(*result),
            _ => None,
        })
        .expect("kim result");
    assert_eq!(sam_res, CommandResult::Ok);
    assert_eq!(kim_res, CommandResult::ItemGone);
    assert_eq!(songs(net.host.state()), vec!["a", "c"]);

    assert_eq!(
        net.run(kim, &add("d", Placement::AfterItem, item_b)),
        CommandResult::ItemGone
    );
    assert_eq!(
        net.run(kim, &with_id(CommandKind::PlayItem, item_b)),
        CommandResult::ItemGone
    );
    assert_eq!(
        net.run(kim, &with_id(CommandKind::Remove, item_b)),
        CommandResult::ItemGone
    );
    assert_eq!(net.peer(sam).member.state(), net.host.state());
}

#[test]
fn member_does_everything_in_mode_1() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c"] {
        assert_eq!(net.run(sam, &add_end(id)), CommandResult::Ok);
    }
    let q = ids(net.host.state());
    assert_eq!(net.run(sam, &command(CommandKind::Next)), CommandResult::Ok);
    assert_eq!(net.host.state().current_item_id, q[0]);
    assert!(net.host.state().playing);
    assert_eq!(net.run(sam, &command(CommandKind::Next)), CommandResult::Ok);
    assert_eq!(net.host.state().current_item_id, q[1]);
    assert_eq!(
        net.run(sam, &command(CommandKind::Previous)),
        CommandResult::Ok
    );
    assert_eq!(net.host.state().current_item_id, q[0]);
    assert_eq!(
        net.run(sam, &command(CommandKind::Pause)),
        CommandResult::Ok
    );
    assert!(!net.host.state().playing);
    assert_eq!(net.run(sam, &seek(5_000_000_000)), CommandResult::Ok);
    assert_eq!(net.host.state().position_ns, 5_000_000_000);
    assert_eq!(net.run(sam, &seek(-1)), CommandResult::Invalid);
    assert_eq!(net.run(sam, &command(CommandKind::Play)), CommandResult::Ok);
    assert!(net.host.state().playing);
    assert_eq!(
        net.run(sam, &mv(q[0], Placement::End, 0)),
        CommandResult::Ok
    );
    assert_eq!(songs(net.host.state()), vec!["b", "c", "a"]);
    assert_eq!(
        net.run(sam, &mv(q[2], Placement::AfterItem, q[1])),
        CommandResult::Ok
    );
    assert_eq!(songs(net.host.state()), vec!["b", "c", "a"]);
    assert_eq!(
        net.run(sam, &mv(q[2], Placement::AfterCurrent, 0)),
        CommandResult::Ok
    );
    assert_eq!(songs(net.host.state()), vec!["b", "a", "c"]);
    assert_eq!(
        net.run(sam, &mv(q[1], Placement::AfterCurrent, 0)),
        CommandResult::Ok
    );
    assert_eq!(songs(net.host.state()), vec!["a", "b", "c"]);
    assert_eq!(
        net.run(sam, &add("n", Placement::AfterCurrent, 0)),
        CommandResult::Ok
    );
    assert_eq!(net.host.state().queue[1].song.song_id, Text::from("n"));
    assert_eq!(net.host.state().queue[1].added_by, Text::from("Sam"));
    assert_eq!(
        net.run(sam, &command(CommandKind::SetShuffle)),
        CommandResult::Ok
    );
    assert_eq!(
        net.run(sam, &command(CommandKind::Clear)),
        CommandResult::Ok
    );
    assert!(net.host.state().queue.is_empty());
    assert_eq!(net.host.state().current_item_id, 0);
    assert_eq!(
        net.run(sam, &command(CommandKind::Next)),
        CommandResult::NothingToPlay
    );
    assert_eq!(
        net.run(sam, &command(CommandKind::Play)),
        CommandResult::NothingToPlay
    );
    assert_eq!(net.peer(sam).member.state(), net.host.state());
}

#[test]
fn play_wins_inside_the_window() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.run(sam, &add_end("a"));
    net.run(sam, &command(CommandKind::Play));

    assert_eq!(
        net.fire(sam, &command(CommandKind::Pause)).result,
        CommandResult::Ok
    );
    assert!(!net.host.state().playing);
    net.clock.advance_ns(100_000_000);
    assert_eq!(
        net.fire(kim, &command(CommandKind::Play)).result,
        CommandResult::Ok
    );
    assert!(net.host.state().playing);

    net.run(sam, &command(CommandKind::Pause));
    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(sam, &command(CommandKind::Play)).result,
        CommandResult::Ok
    );
    net.clock.advance_ns(100_000_000);
    let dropped = net.fire(kim, &command(CommandKind::Pause));
    assert_eq!(dropped.result, CommandResult::PlayWins);
    assert_eq!(dropped.winner, "Sam");
    assert!(net.host.state().playing);
    assert_eq!(net.peer(kim).member.state(), net.host.state());

    net.clock.advance_ns(TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(kim, &command(CommandKind::Pause)).result,
        CommandResult::Ok
    );
    assert!(!net.host.state().playing);
}

#[test]
fn pause_against_pause_is_ok() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.run(sam, &add_end("a"));
    net.run(sam, &command(CommandKind::Play));

    let sam_before = net.peer(sam).events.len();
    let kim_before = net.peer(kim).events.len();
    net.peer_mut(sam)
        .member
        .send_command(&command(CommandKind::Pause));
    net.peer_mut(kim)
        .member
        .send_command(&command(CommandKind::Pause));
    net.pump();

    let sam_res = net.peer(sam).events[sam_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished { result, .. } => Some(*result),
            _ => None,
        })
        .expect("sam");
    let kim_res = net.peer(kim).events[kim_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished { result, .. } => Some(*result),
            _ => None,
        })
        .expect("kim");
    assert_eq!(sam_res, CommandResult::Ok);
    assert_eq!(kim_res, CommandResult::Ok);
    assert!(!net.host.state().playing);
}

#[test]
fn stale_next_is_dropped() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    for id in ["a", "b", "c"] {
        net.run(sam, &add_end(id));
    }
    net.run(sam, &command(CommandKind::Play));
    let items = ids(net.host.state());
    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);

    let sam_before = net.peer(sam).events.len();
    let kim_before = net.peer(kim).events.len();
    net.peer_mut(sam)
        .member
        .send_command(&command(CommandKind::Next));
    net.peer_mut(kim)
        .member
        .send_command(&command(CommandKind::Next));
    net.pump();

    let sam_fin = net.peer(sam).events[sam_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished {
                result,
                winner_name,
                ..
            } => Some((*result, winner_name.clone())),
            _ => None,
        })
        .expect("sam");
    let kim_fin = net.peer(kim).events[kim_before..]
        .iter()
        .find_map(|e| match e {
            MemberSessionEvent::CommandFinished {
                result,
                winner_name,
                ..
            } => Some((*result, winner_name.clone())),
            _ => None,
        })
        .expect("kim");
    assert_eq!(sam_fin.0, CommandResult::Ok);
    assert!(sam_fin.1.is_empty());
    assert_eq!(kim_fin.0, CommandResult::Stale);
    assert_eq!(kim_fin.1, Text::from("Sam"));
    assert_eq!(net.host.state().current_item_id, items[1]);
    assert_eq!(net.peer(kim).member.state(), net.host.state());
}

#[test]
fn same_member_can_skip_two_songs() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c"] {
        net.run(sam, &add_end(id));
    }
    net.run(sam, &command(CommandKind::Play));
    let items = ids(net.host.state());
    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(sam, &command(CommandKind::Next)).result,
        CommandResult::Ok
    );
    assert_eq!(
        net.fire(sam, &command(CommandKind::Next)).result,
        CommandResult::Ok
    );
    assert_eq!(net.host.state().current_item_id, items[2]);

    let mut old = command(CommandKind::Previous);
    old.state_seen = true;
    old.seen_item_id = items[0];
    old.seen_playing = true;
    assert_eq!(net.fire(sam, &old).result, CommandResult::Ok);
    assert_eq!(net.host.state().current_item_id, items[1]);
}

#[test]
fn window_ends_after_half_a_second() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    for id in ["a", "b", "c"] {
        net.run(sam, &add_end(id));
    }
    net.run(sam, &command(CommandKind::Play));
    let items = ids(net.host.state());
    let mut stale = command(CommandKind::Next);
    stale.state_seen = true;
    stale.seen_item_id = items[0];
    stale.seen_playing = true;

    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(sam, &command(CommandKind::Next)).result,
        CommandResult::Ok
    );
    net.clock.advance_ns(TRANSPORT_DEBOUNCE_NS - 1);
    assert_eq!(net.fire(kim, &stale).result, CommandResult::Stale);
    assert_eq!(net.host.state().current_item_id, items[1]);
    net.clock.advance_ns(1);
    assert_eq!(net.fire(kim, &stale).result, CommandResult::Ok);
    assert_eq!(net.host.state().current_item_id, items[2]);
}

#[test]
fn first_seek_wins() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.run(sam, &add_end("a"));
    net.run(sam, &command(CommandKind::Play));
    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);

    assert_eq!(
        net.fire(sam, &seek(10_000_000_000)).result,
        CommandResult::Ok
    );
    net.clock.advance_ns(200_000_000);
    let dropped = net.fire(kim, &seek(20_000_000_000));
    assert_eq!(dropped.result, CommandResult::SeekTaken);
    assert_eq!(dropped.winner, "Sam");
    assert_eq!(net.host.state().position_ns, 10_000_000_000);
    assert_eq!(
        net.fire(sam, &seek(12_000_000_000)).result,
        CommandResult::Ok
    );

    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(kim, &seek(20_000_000_000)).result,
        CommandResult::Ok
    );
    assert_eq!(net.host.state().position_ns, 20_000_000_000);
}

#[test]
fn host_commands_are_stale_only_with_an_expectation() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c"] {
        net.run(sam, &add_end(id));
    }
    net.run(sam, &command(CommandKind::Play));
    let items = ids(net.host.state());
    net.clock.advance_ns(2 * TRANSPORT_DEBOUNCE_NS);
    assert_eq!(
        net.fire(sam, &command(CommandKind::Next)).result,
        CommandResult::Ok
    );

    let (res, winner) = net
        .host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Next));
    assert_eq!(res, CommandResult::Ok);
    assert_eq!(net.host.state().current_item_id, items[2]);
    assert!(winner.is_empty());

    net.run(sam, &command(CommandKind::Play));
    assert_eq!(
        net.fire(sam, &command(CommandKind::Previous)).result,
        CommandResult::Ok
    );
    let mut old = command(CommandKind::Next);
    old.state_seen = true;
    old.seen_item_id = items[2];
    old.seen_playing = true;
    let (res2, winner2) = net.host.apply_command(HOST_MEMBER_ID, &old);
    assert_eq!(res2, CommandResult::Stale);
    assert_eq!(winner2, Text::from("Sam"));
}

#[test]
fn conflict_rules_do_not_change_mode_2() {
    let mut net = Net::new(GroupMode::HostControl);
    let sam = net.join("Sam");
    let denied = net.fire(sam, &command(CommandKind::Pause));
    assert_eq!(denied.result, CommandResult::NotAllowed);
    assert!(denied.winner.is_empty());

    net.host.apply_command(HOST_MEMBER_ID, &add_end("a"));
    net.host.apply_command(HOST_MEMBER_ID, &add_end("b"));
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play))
            .0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &command(CommandKind::Next))
            .0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &command(CommandKind::Pause))
            .0,
        CommandResult::Ok
    );
    assert!(!net.host.state().playing);
    assert_eq!(net.fire(sam, &suggest("x")).result, CommandResult::Ok);
}

#[test]
fn member_cannot_change_anything_in_mode_2() {
    let mut net = Net::new(GroupMode::HostControl);
    let sam = net.join("Sam");
    assert_eq!(
        net.host.apply_command(HOST_MEMBER_ID, &add_end("a")).0,
        CommandResult::Ok
    );
    net.pump();
    let item = net.host.state().queue[0].item_id;
    let before = net.host.state().clone();

    let mut repeat = command(CommandKind::SetRepeat);
    repeat.repeat = RepeatMode::One;
    let refused = vec![
        add_end("b"),
        with_id(CommandKind::Remove, item),
        mv(item, Placement::Front, 0),
        command(CommandKind::Clear),
        with_id(CommandKind::PlayItem, item),
        command(CommandKind::Play),
        command(CommandKind::Pause),
        seek(1),
        command(CommandKind::Next),
        command(CommandKind::Previous),
        command(CommandKind::SetShuffle),
        repeat,
        set_mode(GroupMode::Equal),
        accept(1, Placement::End),
        with_id(CommandKind::Reject, 1),
    ];
    for c in refused {
        assert_eq!(net.run(sam, &c), CommandResult::NotAllowed);
    }
    assert_eq!(net.host.state(), &before);
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play))
            .0,
        CommandResult::Ok
    );
    assert!(net.host.state().playing);
}

#[test]
fn suggestions_are_accepted_rejected_and_withdrawn() {
    let mut net = Net::new(GroupMode::HostControl);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.host.apply_command(HOST_MEMBER_ID, &add_end("a"));
    net.host.apply_command(HOST_MEMBER_ID, &add_end("b"));
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    net.host.take_events();
    net.pump();
    net.host_events.clear();

    assert_eq!(net.run(sam, &suggest("s1")), CommandResult::Ok);
    assert_eq!(net.run(sam, &suggest("s2")), CommandResult::Ok);
    assert_eq!(net.run(kim, &suggest("k1")), CommandResult::Ok);
    let added_count = net
        .host_events
        .iter()
        .filter(|e| matches!(e, HostSessionEvent::SuggestionAdded(_)))
        .count();
    assert_eq!(added_count, 3);
    assert_eq!(net.host.state().suggestions.len(), 3);
    assert_eq!(
        net.host.state().suggestions[0].member_name,
        Text::from("Sam")
    );
    assert_eq!(
        net.peer(kim).member.state().suggestions,
        net.host.state().suggestions
    );
    let open = net.host.state().suggestions.clone();

    let sam_before = net.peer(sam).events.len();
    let kim_before = net.peer(kim).events.len();
    assert_eq!(
        net.host
            .apply_command(
                HOST_MEMBER_ID,
                &accept(open[0].suggestion_id, Placement::AfterCurrent),
            )
            .0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host
            .apply_command(
                HOST_MEMBER_ID,
                &accept(open[2].suggestion_id, Placement::End)
            )
            .0,
        CommandResult::Ok
    );
    assert_eq!(
        net.host
            .apply_command(
                HOST_MEMBER_ID,
                &with_id(CommandKind::Reject, open[1].suggestion_id),
            )
            .0,
        CommandResult::Ok
    );
    net.pump();

    assert_eq!(songs(net.host.state()), vec!["a", "s1", "b", "k1"]);
    assert_eq!(net.host.state().queue[1].added_by, Text::from("Sam"));
    assert_eq!(net.host.state().queue[3].added_by, Text::from("Kim"));
    assert!(net.host.state().suggestions.is_empty());

    let sam_resolved: Vec<SuggestionEnd> = net.peer(sam).events[sam_before..]
        .iter()
        .filter_map(|e| match e {
            MemberSessionEvent::SuggestionResolved { end, .. } => Some(*end),
            _ => None,
        })
        .collect();
    let kim_resolved: Vec<SuggestionEnd> = net.peer(kim).events[kim_before..]
        .iter()
        .filter_map(|e| match e {
            MemberSessionEvent::SuggestionResolved { end, .. } => Some(*end),
            _ => None,
        })
        .collect();
    assert_eq!(
        sam_resolved,
        vec![SuggestionEnd::Accepted, SuggestionEnd::Rejected]
    );
    assert_eq!(kim_resolved.len(), 1);
    assert_eq!(net.peer(sam).member.state(), net.host.state());
    assert_eq!(net.peer(kim).member.state(), net.host.state());

    assert_eq!(
        net.host
            .apply_command(
                HOST_MEMBER_ID,
                &with_id(CommandKind::Reject, open[1].suggestion_id),
            )
            .0,
        CommandResult::SuggestionGone
    );
    assert_eq!(net.run(sam, &suggest("s3")), CommandResult::Ok);
    let s3 = net.host.state().suggestions[0].suggestion_id;
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &accept(s3, Placement::Front))
            .0,
        CommandResult::Invalid
    );
    assert_eq!(net.host.state().suggestions.len(), 1);

    let sam_before2 = net.peer(sam).events.len();
    assert_eq!(
        net.run(kim, &with_id(CommandKind::Withdraw, s3)),
        CommandResult::NotOwner
    );
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Withdraw, s3))
            .0,
        CommandResult::NotOwner
    );
    assert_eq!(net.host.state().suggestions.len(), 1);
    assert_eq!(
        net.run(sam, &with_id(CommandKind::Withdraw, s3)),
        CommandResult::Ok
    );
    assert!(net.host.state().suggestions.is_empty());
    assert!(net.peer(kim).member.state().suggestions.is_empty());
    let sam_resolved2: usize = net.peer(sam).events[sam_before2..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::SuggestionResolved { .. }))
        .count();
    assert_eq!(sam_resolved2, 0);
    assert_eq!(
        net.run(sam, &with_id(CommandKind::Withdraw, s3)),
        CommandResult::SuggestionGone
    );
}

#[test]
fn suggestion_rules_and_limits() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    assert_eq!(net.run(sam, &suggest("x")), CommandResult::WrongMode);
    net.host
        .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::HostControl));
    net.pump();
    assert_eq!(
        net.host.apply_command(HOST_MEMBER_ID, &suggest("x")).0,
        CommandResult::NotAllowed
    );
    let mut empty = suggest("x");
    empty.song.song_id = Text::empty();
    assert_eq!(net.run(sam, &empty), CommandResult::Invalid);
    for i in 0..limits::MAX_SUGGESTIONS_PER_MEMBER {
        assert_eq!(net.run(sam, &suggest(&i.to_string())), CommandResult::Ok);
    }
    assert_eq!(net.run(sam, &suggest("more")), CommandResult::LimitReached);
}

#[test]
fn mode_switches_move_suggestions_to_the_queue() {
    let mut net = Net::new(GroupMode::HostControl);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.host.apply_command(HOST_MEMBER_ID, &add_end("a"));
    net.run(sam, &suggest("s1"));
    net.run(kim, &suggest("k1"));
    net.run(sam, &suggest("s2"));

    let sam_before = net.peer(sam).events.len();
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::Equal))
            .0,
        CommandResult::Ok
    );
    net.pump();
    let mode_events = net.peer(sam).events[sam_before..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::ModeChanged(_)))
        .count();
    assert_eq!(mode_events, 1);
    assert_eq!(net.peer(sam).member.state().mode, GroupMode::Equal);
    assert_eq!(songs(net.host.state()), vec!["a", "s1", "k1", "s2"]);
    assert_eq!(net.host.state().queue[1].added_by, Text::from("Sam"));
    assert_eq!(net.host.state().queue[2].added_by, Text::from("Kim"));
    assert_eq!(net.host.state().queue[3].added_by, Text::from("Sam"));
    assert!(net.host.state().suggestions.is_empty());
    assert_eq!(net.peer(sam).member.state(), net.host.state());
    assert_eq!(net.peer(kim).member.state(), net.host.state());

    let version = net.host.state().version;
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::Equal))
            .0,
        CommandResult::Ok
    );
    assert_eq!(net.host.state().version, version);

    assert_eq!(net.run(sam, &add_end("z")), CommandResult::Ok);
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::HostControl))
            .0,
        CommandResult::Ok
    );
    net.pump();
    assert_eq!(net.peer(kim).member.state().mode, GroupMode::HostControl);
    assert_eq!(net.run(kim, &add_end("y")), CommandResult::NotAllowed);
    assert_eq!(net.peer(kim).member.state(), net.host.state());
}

#[test]
fn notices_go_to_the_other_members_in_mode_1_only() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    for id in ["a", "b"] {
        net.run(sam, &add_end(id));
    }

    let sam_before = net.peer(sam).events.len();
    let kim_before = net.peer(kim).events.len();
    net.host.take_events();
    net.host_events.clear();

    net.run(sam, &command(CommandKind::Next));
    net.run(sam, &command(CommandKind::Next));
    net.run(sam, &command(CommandKind::Previous));
    net.run(sam, &seek(1000));
    net.run(sam, &command(CommandKind::Pause));
    net.run(sam, &command(CommandKind::Pause));
    net.run(sam, &command(CommandKind::Play));
    net.run(sam, &command(CommandKind::Clear));
    net.run(sam, &command(CommandKind::Clear));

    let expected = [
        NoticeAction::Next,
        NoticeAction::Next,
        NoticeAction::Previous,
        NoticeAction::Seek,
        NoticeAction::Pause,
        NoticeAction::Resume,
        NoticeAction::Clear,
    ];
    let kim_notices: Vec<Notice> = net.peer(kim).events[kim_before..]
        .iter()
        .filter_map(|e| match e {
            MemberSessionEvent::Notice(n) => Some(n.clone()),
            _ => None,
        })
        .collect();
    let host_notices: Vec<Notice> = net
        .host_events
        .iter()
        .filter_map(|e| match e {
            HostSessionEvent::Notice(n) => Some(n.clone()),
            _ => None,
        })
        .collect();
    let sam_notices = net.peer(sam).events[sam_before..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::Notice(_)))
        .count();

    assert_eq!(kim_notices.len(), expected.len());
    assert_eq!(host_notices.len(), expected.len());
    assert_eq!(sam_notices, 0);
    for (n, &act) in kim_notices.iter().zip(expected.iter()) {
        assert_eq!(n.action, act);
        assert_eq!(n.member_name, Text::from("Sam"));
    }

    let sam_before2 = net.peer(sam).events.len();
    let kim_before2 = net.peer(kim).events.len();
    net.host_events.clear();
    net.host.apply_command(HOST_MEMBER_ID, &add_end("c"));
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Next));
    net.host.apply_command(HOST_MEMBER_ID, &seek(1));
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Pause));
    net.host
        .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::HostControl));
    net.run(sam, &command(CommandKind::Next));
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Next));
    net.host_events.extend(net.host.take_events());
    net.pump();

    assert_eq!(
        net.peer(kim).events[kim_before2..]
            .iter()
            .filter(|e| matches!(e, MemberSessionEvent::Notice(_)))
            .count(),
        0
    );
    assert_eq!(
        net.host_events
            .iter()
            .filter(|e| matches!(e, HostSessionEvent::Notice(_)))
            .count(),
        0
    );
    assert_eq!(
        net.peer(sam).events[sam_before2..]
            .iter()
            .filter(|e| matches!(e, MemberSessionEvent::Notice(_)))
            .count(),
        0
    );
}

#[test]
fn leaving_members_keep_their_suggestions() {
    let mut net = Net::new(GroupMode::HostControl);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.host.take_events();
    net.host_events.clear();
    let kim_before = net.peer(kim).events.len();

    net.run(sam, &suggest("s1"));
    net.leave(sam);

    let host_left: Vec<Text> = net
        .host_events
        .iter()
        .filter_map(|e| match e {
            HostSessionEvent::MemberLeft(n) => Some(n.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(host_left, vec![Text::from("Sam")]);
    let kim_left = net.peer(kim).events[kim_before..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::MemberLeft(_)))
        .count();
    assert_eq!(kim_left, 1);
    assert_eq!(net.host.state().members.len(), 2);
    assert_eq!(net.host.state().suggestions.len(), 1);
    assert_eq!(
        net.host.state().suggestions[0].member_name,
        Text::from("Sam")
    );
    assert_eq!(net.peer(kim).member.state(), net.host.state());
    assert_eq!(
        net.host
            .apply_command(sam, &with_id(CommandKind::Withdraw, 1))
            .0,
        CommandResult::NotMember
    );
    assert_eq!(
        net.host
            .apply_command(HOST_MEMBER_ID, &accept(1, Placement::End))
            .0,
        CommandResult::Ok
    );
    assert_eq!(net.host.state().queue[0].added_by, Text::from("Sam"));

    let kim_before2 = net.peer(kim).events.len();
    let host_before2 = net.host_events.len();
    net.join("Lee");
    let kim_joined: Vec<Text> = net.peer(kim).events[kim_before2..]
        .iter()
        .filter_map(|e| match e {
            MemberSessionEvent::MemberJoined(n) => Some(n.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(kim_joined, vec![Text::from("Lee")]);
    let host_joined = net.host_events[host_before2..]
        .iter()
        .filter(|e| matches!(e, HostSessionEvent::MemberJoined(_)))
        .count();
    assert_eq!(host_joined, 1);

    net.host.member_disconnected(99);
    net.host_events.extend(net.host.take_events());
    assert_eq!(
        net.host_events
            .iter()
            .filter(|e| matches!(e, HostSessionEvent::MemberLeft(_)))
            .count(),
        1
    );
}

#[test]
fn garbage_and_spoofing_are_handled() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    net.run(sam, &add_end("a"));
    let before = net.host.state().clone();

    for msg_type in [
        MessageType::Hello as u8,
        MessageType::Command as u8,
        MessageType::Snapshot as u8,
        99,
        0,
    ] {
        net.host.handle_message(sam, msg_type, &[]);
        net.host.handle_message(sam, msg_type, &[0xff; 300]);
        net.host
            .handle_message(sam, msg_type, &vec![b'x'; 2_000_000]);
        net.peer_mut(sam)
            .member
            .handle_message(msg_type, &[0xff; 300]);
        net.peer_mut(sam)
            .member
            .handle_message(msg_type, &vec![b'x'; 2_000_000]);
    }
    net.host.handle_message(
        HOST_MEMBER_ID,
        MessageType::Command as u8,
        &encode_command(&CommandMessage {
            request_id: 1,
            command: set_mode(GroupMode::HostControl),
        }),
    );
    net.host.handle_message(
        sam,
        MessageType::Hello as u8,
        &encode_hello(&flutterplay_group::Hello {
            name: Text::from("Kim"),
        }),
    );
    net.pump();
    assert_eq!(net.host.state(), &before);
    assert_eq!(net.peer(sam).member.state(), &before);

    net.host
        .apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::HostControl));
    net.run(sam, &suggest("s"));
    let id = net.host.state().suggestions[0].suggestion_id;
    assert_eq!(net.host.state().suggestions[0].member_id, sam);
    assert_eq!(
        net.run(kim, &with_id(CommandKind::Withdraw, id)),
        CommandResult::NotOwner
    );

    let payload = encode_command(&CommandMessage {
        request_id: 1,
        command: command(CommandKind::Play),
    });
    net.host.take_events();
    net.host
        .handle_message(77, MessageType::Command as u8, &payload);
    let evs = net.host.take_events();
    assert!(
        !evs.iter()
            .any(|e| matches!(e, HostSessionEvent::PlaybackChanged))
    );
    assert_eq!(
        net.host.apply_command(77, &command(CommandKind::Play)).0,
        CommandResult::NotMember
    );
}

#[test]
fn a_member_asks_for_a_new_snapshot_when_an_update_is_missing() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    let kim = net.join("Kim");
    let kim_before = net.peer(kim).events.len();

    net.drop_type = Some(MessageType::QueueInsert as u8);
    net.run(sam, &add_end("a"));
    net.drop_type = None;
    assert!(net.peer(kim).member.state().queue.is_empty());

    net.run(sam, &add_end("b"));
    let desynced = net.peer(kim).events[kim_before..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::Desynced))
        .count();
    assert_eq!(desynced, 1);
    assert_eq!(net.peer(kim).member.state(), net.host.state());
    assert_eq!(songs(net.peer(kim).member.state()), vec!["a", "b"]);

    net.run(sam, &add_end("c"));
    assert_eq!(net.peer(kim).member.state(), net.host.state());
    let desynced2 = net.peer(kim).events[kim_before..]
        .iter()
        .filter(|e| matches!(e, MemberSessionEvent::Desynced))
        .count();
    assert_eq!(desynced2, 1);
}

#[test]
fn playback_follows_the_repeat_and_shuffle_modes() {
    let mut net = Net::new(GroupMode::Equal);
    for id in ["a", "b", "c"] {
        net.host.apply_command(HOST_MEMBER_ID, &add_end(id));
    }
    let q = ids(net.host.state());
    net.host.take_events();
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    assert_eq!(net.host.state().current_item_id, q[0]);

    net.host.track_finished();
    assert_eq!(net.host.state().current_item_id, q[1]);
    net.host.track_finished();
    net.host.track_finished();
    assert_eq!(net.host.state().current_item_id, q[2]);
    assert!(!net.host.state().playing);

    let mut repeat = command(CommandKind::SetRepeat);
    repeat.repeat = RepeatMode::All;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    net.host.track_finished();
    assert_eq!(net.host.state().current_item_id, q[0]);
    assert!(net.host.state().playing);
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Previous));
    assert_eq!(net.host.state().current_item_id, q[2]);

    repeat.repeat = RepeatMode::One;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    net.host.track_finished();
    assert_eq!(net.host.state().current_item_id, q[2]);

    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::SetShuffle));
    let mut shuffle_on = command(CommandKind::SetShuffle);
    shuffle_on.flag = true;
    net.host.apply_command(HOST_MEMBER_ID, &shuffle_on);
    repeat.repeat = RepeatMode::Off;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    for _ in 0..50 {
        let before = net.host.state().current_item_id;
        net.host
            .apply_command(HOST_MEMBER_ID, &command(CommandKind::Next));
        assert_ne!(net.host.state().current_item_id, before);
    }

    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::SetShuffle));
    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::PlayItem, q[1]));
    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, q[1]));
    assert_eq!(net.host.state().current_item_id, q[2]);
    assert!(net.host.state().playing);
    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, q[2]));
    assert_eq!(net.host.state().current_item_id, 0);
    assert!(!net.host.state().playing);
    let current_changes = net
        .host
        .take_events()
        .into_iter()
        .filter(|e| matches!(e, HostSessionEvent::CurrentItemChanged(_)))
        .count();
    assert!(current_changes > 0);
}

#[test]
fn upcoming_item_follows_the_order_and_the_repeat_modes() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c"] {
        net.host.apply_command(HOST_MEMBER_ID, &add_end(id));
    }
    let q = ids(net.host.state());
    assert_eq!(net.host.state().upcoming_item_id, 0);

    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    assert_eq!(net.host.state().upcoming_item_id, q[1]);
    assert!(!net.host.state().advanced);
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());

    net.host.track_finished();
    assert_eq!(net.host.state().current_item_id, q[1]);
    assert_eq!(net.host.state().upcoming_item_id, q[2]);
    assert!(net.host.state().advanced);
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Pause));
    assert!(net.host.state().advanced);
    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::PlayItem, q[1]));
    assert!(!net.host.state().advanced);

    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::PlayItem, q[2]));
    assert_eq!(net.host.state().upcoming_item_id, 0);
    let mut repeat = command(CommandKind::SetRepeat);
    repeat.repeat = RepeatMode::All;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    assert_eq!(net.host.state().upcoming_item_id, q[0]);
    repeat.repeat = RepeatMode::One;
    net.host.apply_command(HOST_MEMBER_ID, &repeat);
    assert_eq!(net.host.state().upcoming_item_id, q[2]);
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());
}

#[test]
fn shuffle_chooses_the_upcoming_item_ahead_and_keeps_it() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c", "d"] {
        net.host.apply_command(HOST_MEMBER_ID, &add_end(id));
    }
    let mut shuffle_on = command(CommandKind::SetShuffle);
    shuffle_on.flag = true;
    net.host.apply_command(HOST_MEMBER_ID, &shuffle_on);
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    for _ in 0..30 {
        let current = net.host.state().current_item_id;
        let upcoming = net.host.state().upcoming_item_id;
        assert_ne!(upcoming, 0);
        assert_ne!(upcoming, current);
        assert!(
            net.host
                .state()
                .queue
                .iter()
                .any(|item| item.item_id == upcoming)
        );
        net.host.apply_command(HOST_MEMBER_ID, &add_end("x"));
        let last_id = net.host.state().queue.last().expect("last").item_id;
        net.host
            .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, last_id));
        assert_eq!(net.host.state().upcoming_item_id, upcoming);
        net.pump();
        assert_eq!(net.peer(sam).member.state().upcoming_item_id, upcoming);
        net.host.track_finished();
        assert_eq!(net.host.state().current_item_id, upcoming);
    }

    let upcoming = net.host.state().upcoming_item_id;
    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, upcoming));
    assert_ne!(net.host.state().upcoming_item_id, upcoming);
    assert_ne!(
        net.host.state().upcoming_item_id,
        net.host.state().current_item_id
    );
    let new_upcoming = net.host.state().upcoming_item_id;
    assert!(
        net.host
            .state()
            .queue
            .iter()
            .any(|item| item.item_id == new_upcoming)
    );
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());
}

#[test]
fn queue_edits_compute_the_upcoming_item_again() {
    let mut net = Net::new(GroupMode::Equal);
    let sam = net.join("Sam");
    for id in ["a", "b", "c"] {
        net.host.apply_command(HOST_MEMBER_ID, &add_end(id));
    }
    let q = ids(net.host.state());
    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Play));
    assert_eq!(net.host.state().upcoming_item_id, q[1]);

    net.host
        .apply_command(HOST_MEMBER_ID, &add("n", Placement::AfterCurrent, 0));
    let inserted = net.host.state().queue[1].item_id;
    assert_eq!(net.host.state().upcoming_item_id, inserted);

    net.host
        .apply_command(HOST_MEMBER_ID, &mv(inserted, Placement::End, 0));
    assert_eq!(net.host.state().upcoming_item_id, q[1]);

    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, q[1]));
    assert_eq!(net.host.state().upcoming_item_id, q[2]);
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());

    net.host
        .apply_command(HOST_MEMBER_ID, &with_id(CommandKind::Remove, q[0]));
    assert_eq!(net.host.state().current_item_id, q[2]);
    assert_eq!(net.host.state().upcoming_item_id, inserted);

    net.host
        .apply_command(HOST_MEMBER_ID, &command(CommandKind::Clear));
    assert_eq!(net.host.state().upcoming_item_id, 0);
    net.pump();
    assert_eq!(net.peer(sam).member.state(), net.host.state());
}

async fn wait_member_event<F>(
    rx: &mut mpsc::UnboundedReceiver<MemberSessionEvent>,
    mut pred: F,
) -> MemberSessionEvent
where
    F: FnMut(&MemberSessionEvent) -> bool,
{
    timeout(Duration::from_secs(5), async {
        loop {
            let ev = rx.recv().await.expect("member event");
            if pred(&ev) {
                return ev;
            }
        }
    })
    .await
    .expect("member event timeout")
}

async fn wait_until(mut cond: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("condition timeout");
}

#[tokio::test(flavor = "multi_thread")]
async fn session_runs_over_the_real_transport() {
    let host_transport = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host_transport
        .listen(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("listen");
    let host_link = SessionHostLink::new(
        host_transport.clone(),
        GroupSessionHostConfig {
            mode: GroupMode::HostControl,
            host_name: "Host".to_owned(),
            clock: ManualClock::new(),
            sample_songs: None,
            group_name: String::new(),
        },
    );

    let sam_transport = GroupGuestTransport::new(GuestTransportConfig::default()).expect("sam");
    let kim_transport = GroupGuestTransport::new(GuestTransportConfig::default()).expect("kim");
    let sam_link = SessionMemberLink::new(sam_transport.clone(), "Sam");
    let kim_link = SessionMemberLink::new(kim_transport.clone(), "Sam");
    let mut sam_rx = sam_link.subscribe();
    let mut kim_rx = kim_link.subscribe();

    sam_transport.connect_to_host(
        "127.0.0.1",
        host_transport.port(),
        &host_transport.join_key(),
    );
    wait_member_event(&mut sam_rx, |e| matches!(e, MemberSessionEvent::Joined)).await;

    kim_transport.connect_to_host(
        "127.0.0.1",
        host_transport.port(),
        &host_transport.join_key(),
    );
    wait_member_event(&mut kim_rx, |e| matches!(e, MemberSessionEvent::Joined)).await;

    assert_eq!(
        sam_link.with_session(|s| s.self_name().clone()),
        Text::from("Sam")
    );
    assert_eq!(
        kim_link.with_session(|s| s.self_name().clone()),
        Text::from("Sam 2")
    );
    wait_until(|| sam_link.with_session(|s| s.state().members.len() == 3)).await;

    sam_link.update(|s| {
        s.send_command(&add_end("a"));
    });
    let res = wait_member_event(&mut sam_rx, |e| {
        matches!(e, MemberSessionEvent::CommandFinished { .. })
    })
    .await;
    assert!(matches!(
        res,
        MemberSessionEvent::CommandFinished {
            result: CommandResult::NotAllowed,
            ..
        }
    ));

    sam_link.update(|s| {
        s.send_command(&suggest("a"));
    });
    wait_until(|| host_link.with_session(|s| s.state().suggestions.len() == 1)).await;
    wait_until(|| kim_link.with_session(|s| s.state().suggestions.len() == 1)).await;

    let sug_id = host_link.with_session(|s| s.state().suggestions[0].suggestion_id);
    let accept_res = host_link.update(|s| {
        s.apply_command(HOST_MEMBER_ID, &accept(sug_id, Placement::End))
            .0
    });
    assert_eq!(accept_res, CommandResult::Ok);
    wait_until(|| kim_link.with_session(|s| s.state().queue.len() == 1)).await;

    host_link.update(|s| s.apply_command(HOST_MEMBER_ID, &set_mode(GroupMode::Equal)));
    wait_until(|| sam_link.with_session(|s| s.state().mode == GroupMode::Equal)).await;
    sam_link.update(|s| {
        s.send_command(&command(CommandKind::Play));
    });
    let notice =
        wait_member_event(&mut kim_rx, |e| matches!(e, MemberSessionEvent::Notice(_))).await;
    assert_eq!(
        notice,
        MemberSessionEvent::Notice(Notice {
            member_name: Text::from("Sam"),
            action: NoticeAction::Resume,
        })
    );
    assert!(host_link.with_session(|s| s.state().playing));
    wait_until(|| {
        let h = host_link.with_session(|s| s.state().clone());
        let k = kim_link.with_session(|s| s.state().clone());
        k == h
    })
    .await;
    wait_until(|| {
        let h = host_link.with_session(|s| s.state().clone());
        let s_state = sam_link.with_session(|s| s.state().clone());
        s_state == h
    })
    .await;

    kim_transport.disconnect_from_host();
    wait_until(|| host_link.with_session(|s| s.state().members.len() == 2)).await;
    wait_until(|| {
        let h = host_link.with_session(|s| s.state().clone());
        let s_state = sam_link.with_session(|s| s.state().clone());
        s_state == h
    })
    .await;
}
