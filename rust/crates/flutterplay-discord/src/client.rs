// SPDX-License-Identifier: GPL-3.0-or-later
//! The connection to the local Discord client: the Unix socket "discord-ipc-N".
//!
//! While the client is started, it looks for the socket, makes the handshake, and keeps the connection. When Discord is not there, or the
//! connection breaks, it tries again after a growing delay. All this is quiet: the only result is `state()`. A stopped client makes no
//! connection at all.
//!
//! The client holds one wanted activity (`set_activity()`), always the newest. It sends the activity when the connection is ready and the rate
//! limit of Discord allows it, and it sends nothing when Discord already shows the same activity. Many calls in a short time give one message.
//! A new connection starts with no activity, because Discord removes the activity of a connection that closes.
//!
//! The handle is cheap to clone. A task does the work. The task ends, after the removal of the activity, when the last handle is dropped.

use crate::activity::Activity;
use crate::protocol::{self, Frame, FrameDecoder, INVALID_CLIENT_ID, Op};
use crate::rate_limiter::RateLimiter;
use std::ffi::OsString;
use std::future::pending;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};

/// Discord numbers its sockets from 0. A second client (for example a test version) takes the next number.
const SOCKET_COUNT: usize = 10;
const MAX_ACTIVITY_ERROR_RETRIES: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No connection and no search. The client is off.
    Stopped,
    /// No socket, or no answer. The client waits and tries again.
    NotFound,
    /// A socket is open and the handshake is not finished.
    Connecting,
    /// Discord sent READY.
    Connected,
    /// Discord closed the connection with "Invalid Client ID". The client tries again after the longest delay.
    Rejected,
}

/// The folders in which Discord can put its socket, in the order of Discord: the runtime directory, the folders of its Flatpak and Snap, then
/// the temporary directories (TMPDIR, TMP, TEMP), and "/tmp" (the last place that Discord itself looks at). The caller gives the lookup of
/// the environment variables.
pub fn default_socket_directories(environment: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut directories: Vec<PathBuf> = Vec::new();
    let mut add = |directory: PathBuf| {
        if !directory.as_os_str().is_empty() && !directories.contains(&directory) {
            directories.push(directory);
        }
    };
    let runtime = environment("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_default();
    add(runtime.clone());
    if !runtime.as_os_str().is_empty() {
        // The sandboxes of Discord keep the socket in their own folder of the runtime directory.
        add(runtime.join("app/com.discordapp.Discord"));
        add(runtime.join("snap.discord"));
    }
    for name in ["TMPDIR", "TMP", "TEMP"] {
        add(environment(name).map(PathBuf::from).unwrap_or_default());
    }
    add(PathBuf::from("/tmp"));
    directories
}

enum Command {
    Start(String),
    Stop(oneshot::Sender<()>),
    SetActivity(Option<Activity>),
    SocketDirectories(Vec<PathBuf>),
    RetryDelaysMs(Vec<u64>),
    RateLimit(usize, i64),
    HandshakeTimeoutMs(u64),
}

/// The handle of the client. All calls return at once, except `stop()`.
#[derive(Clone)]
pub struct DiscordClient {
    commands: mpsc::UnboundedSender<Command>,
    state: watch::Receiver<State>,
}

impl DiscordClient {
    /// Make a stopped client that looks for the socket in these folders. The call needs a running tokio runtime.
    pub fn new(socket_directories: Vec<PathBuf>) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let (state_sender, state) = watch::channel(State::Stopped);
        let worker = Worker::new(receiver, state_sender, socket_directories);
        tokio::spawn(worker.run());
        Self { commands, state }
    }

    /// The folders in which Discord can put its socket, for the current process. See `default_socket_directories()`.
    pub fn default_socket_directories() -> Vec<PathBuf> {
        default_socket_directories(|name| std::env::var_os(name))
    }

    /// The settings below are for tests. They apply from the next attempt (the rate limit applies at once and forgets the past events).
    pub fn set_socket_directories(&self, directories: Vec<PathBuf>) {
        self.send(Command::SocketDirectories(directories));
    }

    /// The delays between two attempts, in milliseconds. The last value repeats. The default is 15 s, 30 s, 60 s.
    pub fn set_retry_delays_ms(&self, delays: Vec<u64>) {
        self.send(Command::RetryDelaysMs(delays));
    }

    pub fn set_rate_limit(&self, count: usize, window_ms: i64) {
        self.send(Command::RateLimit(count, window_ms));
    }

    /// The time that Discord has to answer the handshake. The default is 5 s.
    pub fn set_handshake_timeout_ms(&self, ms: u64) {
        self.send(Command::HandshakeTimeoutMs(ms));
    }

    pub fn state(&self) -> State {
        *self.state.borrow()
    }

    /// A receiver that wakes when the state changes.
    pub fn subscribe(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    /// Start the search and the connection with this application ID. The call does nothing when the client runs with the same ID.
    /// With another ID, the client stops first and then starts again.
    pub fn start(&self, application_id: &str) {
        self.send(Command::Start(application_id.to_owned()));
    }

    /// Remove the activity, close the connection, and stop all attempts. The removal goes out at once, with no regard for the rate limit.
    /// The call returns when this is done.
    pub async fn stop(&self) {
        let (done, wait) = oneshot::channel();
        if self.commands.send(Command::Stop(done)).is_ok() {
            let _ = wait.await;
        }
    }

    /// Set the activity that Discord shall show. No activity removes it. The call has no effect while the client is stopped.
    pub fn set_activity(&self, activity: Option<Activity>) {
        self.send(Command::SetActivity(activity));
    }

    fn send(&self, command: Command) {
        // A closed channel means that the task has ended: nothing is left to do.
        let _ = self.commands.send(command);
    }
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

fn new_nonce() -> String {
    let mut bytes = [0u8; 16];
    // The nonce only pairs an answer with its command. It is not a secret, so a failure of the generator leaves zeros.
    let _ = getrandom::fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

struct Worker {
    commands: mpsc::UnboundedReceiver<Command>,
    state_sender: watch::Sender<State>,
    state: State,
    application_id: String,
    directories: Vec<PathBuf>,
    candidates: Vec<PathBuf>,
    candidate_index: usize,
    retry_delays_ms: Vec<u64>,
    retry_index: usize,
    handshake_timeout_ms: u64,
    retry_deadline: Option<Instant>,
    handshake_deadline: Option<Instant>,
    send_deadline: Option<Instant>,
    limiter: RateLimiter,
    clock: Instant,
    reader: Option<OwnedReadHalf>,
    writer: Option<OwnedWriteHalf>,
    decoder: FrameDecoder,
    /// The activity that the user of the type wants. `None` until the first call of `set_activity()`.
    wanted: Option<Option<Activity>>,
    /// The activity that Discord shows now, as far as the client knows.
    sent: Option<Activity>,
    force_retry: bool,
    activity_error_retries: u32,
}

impl Worker {
    fn new(
        commands: mpsc::UnboundedReceiver<Command>,
        state_sender: watch::Sender<State>,
        directories: Vec<PathBuf>,
    ) -> Self {
        Self {
            commands,
            state_sender,
            state: State::Stopped,
            application_id: String::new(),
            directories,
            candidates: Vec::new(),
            candidate_index: 0,
            retry_delays_ms: vec![15_000, 30_000, 60_000],
            retry_index: 0,
            handshake_timeout_ms: 5000,
            retry_deadline: None,
            handshake_deadline: None,
            send_deadline: None,
            limiter: RateLimiter::new(5, 20_000),
            clock: Instant::now(),
            reader: None,
            writer: None,
            decoder: FrameDecoder::new(),
            wanted: None,
            sent: None,
            force_retry: false,
            activity_error_retries: 0,
        }
    }

    async fn run(mut self) {
        let mut buffer = vec![0u8; 8192];
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(command) => self.handle_command(command).await,
                    None => {
                        self.stop().await;
                        return;
                    }
                },
                () = at(self.retry_deadline) => {
                    self.retry_deadline = None;
                    self.start_attempt().await;
                }
                () = at(self.handshake_deadline) => {
                    self.handshake_deadline = None;
                    self.on_handshake_failure().await;
                }
                () = at(self.send_deadline) => {
                    self.send_deadline = None;
                    self.flush().await;
                }
                read = async {
                    match self.reader.as_mut() {
                        Some(reader) => reader.read(&mut buffer).await,
                        None => pending().await,
                    }
                } => match read {
                    Ok(count) if count > 0 => self.on_bytes(&buffer[..count]).await,
                    _ => self.on_disconnected().await,
                },
            }
        }
    }

    async fn handle_command(&mut self, command: Command) {
        match command {
            Command::Start(id) => self.start(id).await,
            Command::Stop(done) => {
                self.stop().await;
                let _ = done.send(());
            }
            Command::SetActivity(activity) => self.set_activity(activity).await,
            Command::SocketDirectories(directories) => self.directories = directories,
            Command::RetryDelaysMs(delays) => {
                self.retry_delays_ms = if delays.is_empty() {
                    vec![15_000]
                } else {
                    delays
                }
            }
            Command::RateLimit(count, window_ms) => {
                self.limiter = RateLimiter::new(count, window_ms)
            }
            Command::HandshakeTimeoutMs(ms) => self.handshake_timeout_ms = ms,
        }
    }

    fn now_ms(&self) -> i64 {
        self.clock.elapsed().as_millis() as i64
    }

    fn set_state(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            self.state_sender.send_replace(state);
        }
    }

    async fn start(&mut self, application_id: String) {
        if self.state != State::Stopped {
            if application_id == self.application_id {
                return;
            }
            self.stop().await;
        }
        self.application_id = application_id;
        self.retry_index = 0;
        self.start_attempt().await;
    }

    async fn stop(&mut self) {
        if self.state == State::Stopped {
            return;
        }
        // Discord removes the activity when the connection closes. The explicit removal makes it sure, and it comes before the close.
        if self.state == State::Connected && self.sent.is_some() && self.writer.is_some() {
            self.send(None).await;
            if let Some(writer) = self.writer.as_mut() {
                let _ = timeout(Duration::from_millis(200), writer.flush()).await;
            }
        }
        self.retry_deadline = None;
        self.handshake_deadline = None;
        self.send_deadline = None;
        self.close_socket();
        self.application_id.clear();
        self.wanted = None;
        self.sent = None;
        self.force_retry = false;
        self.activity_error_retries = 0;
        self.set_state(State::Stopped);
    }

    async fn start_attempt(&mut self) {
        self.candidates.clear();
        for number in 0..SOCKET_COUNT {
            for directory in &self.directories {
                self.candidates
                    .push(directory.join(format!("discord-ipc-{number}")));
            }
        }
        self.candidate_index = 0;
        self.connect_next().await;
    }

    async fn connect_next(&mut self) {
        while self.candidate_index < self.candidates.len() {
            let path = self.candidates[self.candidate_index].clone();
            self.candidate_index += 1;
            if !Path::new(&path).exists() {
                continue;
            }
            self.set_state(State::Connecting);
            // A socket file that nobody listens at, or that we may not use: try the next one.
            if let Ok(stream) = UnixStream::connect(&path).await {
                self.on_connected(stream).await;
                return;
            }
        }
        self.fail(State::NotFound);
    }

    async fn on_connected(&mut self, stream: UnixStream) {
        let (reader, writer) = stream.into_split();
        self.reader = Some(reader);
        self.writer = Some(writer);
        self.decoder = FrameDecoder::new();
        let handshake = protocol::encode_frame(
            Op::Handshake,
            &protocol::handshake_payload(&self.application_id),
        );
        self.write(&handshake).await;
        self.handshake_deadline =
            Some(Instant::now() + Duration::from_millis(self.handshake_timeout_ms));
    }

    /// A write that fails is not an error here: the read side sees the closed connection and starts the next attempt.
    async fn write(&mut self, bytes: &[u8]) {
        if let Some(writer) = self.writer.as_mut() {
            let _ = writer.write_all(bytes).await;
        }
    }

    async fn on_handshake_failure(&mut self) {
        self.handshake_deadline = None;
        self.close_socket();
        if self.candidate_index < self.candidates.len() {
            self.connect_next().await;
        } else {
            self.fail(State::NotFound);
        }
    }

    async fn on_disconnected(&mut self) {
        if self.state == State::Stopped {
            return;
        }
        if self.state == State::Connecting {
            self.on_handshake_failure().await;
            return;
        }
        self.fail(if self.state == State::Rejected {
            State::Rejected
        } else {
            State::NotFound
        });
    }

    async fn on_bytes(&mut self, bytes: &[u8]) {
        self.decoder.feed(bytes);
        while let Some(frame) = self.decoder.next_frame() {
            if !self.handle_frame(frame).await {
                return; // handle_frame() closed or replaced the connection.
            }
        }
        if self.decoder.failed() {
            if self.state == State::Connecting {
                self.on_handshake_failure().await;
            } else {
                self.fail(State::NotFound);
            }
        }
    }

    async fn handle_frame(&mut self, frame: Frame) -> bool {
        match frame.op {
            Op::Ping => {
                let pong = protocol::encode_frame(Op::Pong, &frame.payload);
                self.write(&pong).await;
            }
            Op::Close => {
                let code =
                    protocol::parse_message(&frame.payload).map_or(0, |message| message.error_code);
                if code == INVALID_CLIENT_ID {
                    self.fail(State::Rejected);
                } else if self.state == State::Connecting {
                    self.on_handshake_failure().await;
                } else {
                    self.fail(State::NotFound);
                }
                return false;
            }
            Op::Frame => {
                let Some(message) = protocol::parse_message(&frame.payload) else {
                    return true;
                };
                if message.is_ready() && self.state == State::Connecting {
                    self.handshake_deadline = None;
                    self.retry_index = 0;
                    self.activity_error_retries = 0;
                    self.force_retry = false;
                    self.sent = None; // A new connection starts with no activity.
                    self.set_state(State::Connected);
                    self.flush().await;
                } else if message.is_error()
                    && self.state == State::Connected
                    && (message.cmd.is_empty() || message.cmd == "SET_ACTIVITY")
                {
                    self.sent = None;
                    self.force_retry = true;
                    if self.activity_error_retries < MAX_ACTIVITY_ERROR_RETRIES
                        && self.wanted.is_some()
                        && self.send_deadline.is_none()
                    {
                        self.activity_error_retries += 1;
                        let backoff = i64::from(self.activity_error_retries) * 500;
                        let wait = self.limiter.wait_ms(self.now_ms()).max(backoff);
                        self.send_deadline =
                            Some(Instant::now() + Duration::from_millis(wait as u64));
                    }
                } else if message.cmd == "SET_ACTIVITY" && !message.is_error() {
                    self.activity_error_retries = 0;
                }
            }
            Op::Handshake | Op::Pong => {}
        }
        true
    }

    /// Close the socket and wait for the next attempt. The state is the result of this attempt.
    fn fail(&mut self, result: State) {
        self.handshake_deadline = None;
        self.send_deadline = None;
        self.close_socket();
        self.sent = None;
        self.force_retry = false;
        self.activity_error_retries = 0;
        self.set_state(result);
        let last = self.retry_delays_ms.len() - 1;
        // After "Invalid Client ID" the next attempt waits the longest time, because Discord limits the connections of one client.
        let delay = if result == State::Rejected {
            self.retry_delays_ms[last]
        } else {
            self.retry_delays_ms[self.retry_index.min(last)]
        };
        self.retry_deadline = Some(Instant::now() + Duration::from_millis(delay));
        self.retry_index += 1;
    }

    fn close_socket(&mut self) {
        self.reader = None;
        self.writer = None;
    }

    async fn set_activity(&mut self, activity: Option<Activity>) {
        if self.state == State::Stopped {
            return;
        }
        self.wanted = Some(activity);
        self.activity_error_retries = 0;
        self.flush().await;
    }

    async fn flush(&mut self) {
        let Some(wanted) = self.wanted.clone() else {
            return;
        };
        if self.state != State::Connected
            || (wanted == self.sent && !self.force_retry)
            || self.send_deadline.is_some()
        {
            return;
        }
        let wait = self.limiter.wait_ms(self.now_ms());
        if wait > 0 {
            self.send_deadline = Some(Instant::now() + Duration::from_millis(wait as u64));
            return;
        }
        self.send(wanted).await;
    }

    async fn send(&mut self, activity: Option<Activity>) {
        let json = activity.as_ref().map(Activity::to_json);
        let payload = protocol::set_activity_payload(
            i64::from(std::process::id()),
            json.as_ref(),
            &new_nonce(),
        );
        self.write(&protocol::encode_frame(Op::Frame, &payload))
            .await;
        let now = self.now_ms();
        self.limiter.record(now);
        self.force_retry = false;
        self.sent = activity;
    }
}
