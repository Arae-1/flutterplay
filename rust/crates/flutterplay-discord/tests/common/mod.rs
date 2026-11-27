// SPDX-License-Identifier: GPL-3.0-or-later
//! A stand-in for the Discord client: a server on a Unix socket "discord-ipc-N" in a folder of the test.
//! It records the frames that it gets, and it answers the handshake as the mode says. No real Discord is needed.
#![allow(dead_code)]

use flutterplay_discord::protocol::{Frame, FrameDecoder, Op, encode_frame};
use serde_json::{Map, Value};
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub const READY: &str = r#"{"cmd":"DISPATCH","data":{"v":1},"evt":"READY"}"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Answer the handshake with READY.
    Ready,
    /// Answer the handshake with a Close frame, code 4000.
    Reject,
    /// Do not answer.
    Silent,
}

enum ClientCommand {
    Write(Vec<u8>),
    Close,
}

type ClientEntry = (usize, mpsc::UnboundedSender<ClientCommand>, JoinHandle<()>);

struct Inner {
    mode: Mutex<Mode>,
    answer_commands_with_error: AtomicBool,
    connections: AtomicUsize,
    frames: Mutex<Vec<Frame>>,
    clients: Mutex<Vec<ClientEntry>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct FakeDiscord {
    path: PathBuf,
    inner: Arc<Inner>,
    accept: Option<JoinHandle<()>>,
}

impl FakeDiscord {
    pub fn new(directory: &Path) -> Self {
        Self::numbered(directory, 0)
    }

    pub fn numbered(directory: &Path, number: usize) -> Self {
        Self {
            path: directory.join(format!("discord-ipc-{number}")),
            inner: Arc::new(Inner {
                mode: Mutex::new(Mode::Ready),
                answer_commands_with_error: AtomicBool::new(false),
                connections: AtomicUsize::new(0),
                frames: Mutex::new(Vec::new()),
                clients: Mutex::new(Vec::new()),
            }),
            accept: None,
        }
    }

    pub fn set_mode(&self, mode: Mode) {
        *lock(&self.inner.mode) = mode;
    }

    /// When true, the server answers each SET_ACTIVITY with an error event.
    pub fn answer_commands_with_error(&self, on: bool) {
        self.inner
            .answer_commands_with_error
            .store(on, Ordering::SeqCst);
    }

    pub fn listen(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let listener = UnixListener::bind(&self.path).expect("bind the fake socket");
        let inner = Arc::clone(&self.inner);
        self.accept = Some(tokio::spawn(async move {
            let mut next_id = 0;
            while let Ok((stream, _)) = listener.accept().await {
                inner.connections.fetch_add(1, Ordering::SeqCst);
                let (sender, receiver) = mpsc::unbounded_channel();
                let task = tokio::spawn(serve(stream, Arc::clone(&inner), next_id, receiver));
                lock(&inner.clients).push((next_id, sender, task));
                next_id += 1;
            }
        }));
    }

    /// Stop listening and drop the connections. The socket file goes away.
    pub fn shut_down(&mut self) {
        if let Some(accept) = self.accept.take() {
            accept.abort();
        }
        let _ = std::fs::remove_file(&self.path);
        self.drop_clients();
    }

    pub fn drop_clients(&self) {
        for (_, sender, _) in lock(&self.inner.clients).iter() {
            let _ = sender.send(ClientCommand::Close);
        }
    }

    pub fn send_to_clients(&self, op: Op, payload: &[u8]) {
        self.send_raw(&encode_frame(op, payload));
    }

    pub fn send_raw(&self, bytes: &[u8]) {
        for (_, sender, _) in lock(&self.inner.clients).iter() {
            let _ = sender.send(ClientCommand::Write(bytes.to_vec()));
        }
    }

    pub fn connection_count(&self) -> usize {
        self.inner.connections.load(Ordering::SeqCst)
    }

    /// Every frame that a client sent, in order.
    pub fn frames(&self) -> Vec<Frame> {
        lock(&self.inner.frames).clone()
    }

    /// The payloads of the frames of the operation "Frame" that hold the command SET_ACTIVITY.
    pub fn commands(&self) -> Vec<Map<String, Value>> {
        self.frames()
            .iter()
            .filter(|frame| frame.op == Op::Frame)
            .filter_map(
                |frame| match serde_json::from_slice::<Value>(&frame.payload) {
                    Ok(Value::Object(object))
                        if object.get("cmd").and_then(Value::as_str) == Some("SET_ACTIVITY") =>
                    {
                        Some(object)
                    }
                    _ => None,
                },
            )
            .collect()
    }

    pub fn handshakes(&self) -> Vec<Map<String, Value>> {
        self.frames()
            .iter()
            .filter(|frame| frame.op == Op::Handshake)
            .filter_map(
                |frame| match serde_json::from_slice::<Value>(&frame.payload) {
                    Ok(Value::Object(object)) => Some(object),
                    _ => None,
                },
            )
            .collect()
    }

    pub fn count_of(&self, op: Op) -> usize {
        self.frames().iter().filter(|frame| frame.op == op).count()
    }
}

impl Drop for FakeDiscord {
    fn drop(&mut self) {
        if let Some(accept) = self.accept.take() {
            accept.abort();
        }
        for (_, _, task) in lock(&self.inner.clients).drain(..) {
            task.abort();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The activity of a SET_ACTIVITY command. A null value (the clear command) gives an empty object.
pub fn activity_of(command: &Map<String, Value>) -> Map<String, Value> {
    command
        .get("args")
        .and_then(|args| args.get("activity"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

pub fn is_clear(command: &Map<String, Value>) -> bool {
    command
        .get("args")
        .and_then(|args| args.get("activity"))
        .is_some_and(Value::is_null)
}

pub fn details_of(command: &Map<String, Value>) -> String {
    activity_of(command)
        .get("details")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

async fn serve(
    stream: UnixStream,
    inner: Arc<Inner>,
    id: usize,
    mut commands: mpsc::UnboundedReceiver<ClientCommand>,
) {
    let (mut reader, mut writer) = stream.into_split();
    let mut decoder = FrameDecoder::new();
    let mut buffer = vec![0u8; 8192];
    loop {
        tokio::select! {
            read = reader.read(&mut buffer) => {
                let Ok(count) = read else { break };
                if count == 0 {
                    break;
                }
                decoder.feed(&buffer[..count]);
                while let Some(frame) = decoder.next_frame() {
                    lock(&inner.frames).push(frame.clone());
                    let mode = *lock(&inner.mode);
                    let answer = match frame.op {
                        Op::Handshake => match mode {
                            Mode::Ready => Some(encode_frame(Op::Frame, READY.as_bytes())),
                            Mode::Reject => Some(encode_frame(Op::Close, br#"{"code":4000,"message":"Invalid Client ID"}"#)),
                            Mode::Silent => None,
                        },
                        Op::Frame if inner.answer_commands_with_error.load(Ordering::SeqCst) => Some(encode_frame(
                            Op::Frame,
                            br#"{"cmd":"SET_ACTIVITY","data":{"code":4000,"message":"bad"},"evt":"ERROR"}"#,
                        )),
                        _ => None,
                    };
                    if let Some(answer) = answer {
                        let _ = writer.write_all(&answer).await;
                    }
                }
            }
            command = commands.recv() => match command {
                Some(ClientCommand::Write(bytes)) => {
                    let _ = writer.write_all(&bytes).await;
                }
                Some(ClientCommand::Close) | None => break,
            },
        }
    }
    lock(&inner.clients).retain(|(client, _, _)| *client != id);
}

/// Wait until the value is the expected value. The check runs every few milliseconds.
pub async fn eventually_eq<T: PartialEq + Debug>(
    timeout_ms: u64,
    mut actual: impl FnMut() -> T,
    expected: T,
) {
    let end = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let value = actual();
        if value == expected {
            return;
        }
        assert!(
            tokio::time::Instant::now() < end,
            "timeout: the value is {value:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

pub async fn eventually(timeout_ms: u64, what: &str, mut condition: impl FnMut() -> bool) {
    let end = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    while !condition() {
        assert!(tokio::time::Instant::now() < end, "timeout: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The time that a test waits for an event (the default of QTRY in Qt is 5 s).
pub const WAIT_MS: u64 = 5000;

pub async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}
