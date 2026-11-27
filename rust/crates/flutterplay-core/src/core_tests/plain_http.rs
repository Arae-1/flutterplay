// SPDX-License-Identifier: GPL-3.0-or-later
//! The confirmation of a connection without TLS: the core sends nothing to the server before the user confirmed the address.

use super::*;

/// A core that waits at the setup form. The tests send the connect commands themselves.
struct Form {
    core: Core,
    updates: UpdateStream,
    transport: Arc<RecordingTransport>,
    session: SessionState,
    _directory: tempfile::TempDir,
}

impl Form {
    fn start() -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let transport = RecordingTransport::ok();
        let platform = Platform {
            tracker_clock: crate::system_tracker_clock(),
            sleep_clock: crate::system_tracker_clock(),
            paths: Arc::new(TempPaths(directory.path().to_path_buf())),
            secrets: Arc::new(MemorySecrets(Mutex::default())),
            player: Box::new(|events| Arc::new(SilentPlayer(events))),
            secondary_player: None,
            transport: Some(transport.clone()),
            group: None,
        };
        let (core, updates) = Core::start(CoreConfig::default(), platform);
        let mut form = Self {
            core,
            updates,
            transport,
            session: SessionState::default(),
            _directory: directory,
        };
        form.until("the setup form", |s| s.phase == SessionPhase::NoServer);
        form
    }

    fn connect(&self, url: &str) {
        self.core.send(Command::Connect {
            name: String::new(),
            url: url.to_owned(),
            user_name: "ann".to_owned(),
            password: "password".to_owned(),
        });
    }

    fn until(&mut self, what: &str, done: impl Fn(&SessionState) -> bool) {
        let end = Instant::now() + WAIT;
        while !done(&self.session) {
            assert!(Instant::now() < end, "timeout while waiting for: {what}");
            if let Some(Update::Session(state)) = self.updates.try_recv() {
                self.session = state;
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// Wait until the core has handled all commands that were sent so far.
    fn settle(&mut self) {
        let id = self.core.send(Command::Refresh { force: false });
        let end = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < end, "timeout while waiting for the answer");
            match self.updates.try_recv() {
                Some(Update::Session(state)) => self.session = state,
                Some(Update::CommandDone(done)) if done == id => return,
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn pings(&self) -> usize {
        self.transport.queries_of("ping").len()
    }
}

#[test]
fn an_unconfirmed_address_sends_no_request() {
    let mut form = Form::start();
    form.connect("http://music.example:4533");
    form.until("the question", |s| s.awaiting_plain_http);
    form.settle();
    assert_eq!(form.pings(), 0);
    assert_eq!(form.session.phase, SessionPhase::NoServer);

    form.core.send(Command::ConfirmPlainHttp);
    form.until("the session", |s| s.phase == SessionPhase::Ready);
    assert!(!form.session.awaiting_plain_http);
    assert!(form.pings() >= 1);
}

#[test]
fn a_cancelled_question_sends_no_request_and_a_late_confirmation_does_nothing() {
    let mut form = Form::start();
    form.connect("http://music.example:4533");
    form.until("the question", |s| s.awaiting_plain_http);
    form.core.send(Command::CancelPlainHttp);
    form.core.send(Command::ConfirmPlainHttp);
    form.settle();
    assert!(!form.session.awaiting_plain_http);
    assert_eq!(form.session.phase, SessionPhase::NoServer);
    assert_eq!(form.pings(), 0);
}

#[test]
fn a_confirmation_that_comes_with_the_connect_works_at_once() {
    let mut form = Form::start();
    form.connect("http://music.example:4533");
    form.core.send(Command::ConfirmPlainHttp);
    form.until("the session", |s| s.phase == SessionPhase::Ready);
    assert!(form.pings() >= 1);
}

#[test]
fn a_confirmed_address_does_not_ask_again_and_a_changed_port_does() {
    let mut form = Form::start();
    form.connect("http://music.example:4533");
    form.core.send(Command::ConfirmPlainHttp);
    form.until("the session", |s| s.phase == SessionPhase::Ready);

    form.core.send(Command::SignInAgain);
    form.until("the setup form", |s| s.phase == SessionPhase::NoServer);
    form.connect("http://music.example:4533");
    form.until("the session again", |s| s.phase == SessionPhase::Ready);
    assert!(!form.session.awaiting_plain_http);

    form.core.send(Command::SignInAgain);
    form.until("the setup form again", |s| {
        s.phase == SessionPhase::NoServer
    });
    form.connect("http://music.example:4534");
    form.until("the question again", |s| s.awaiting_plain_http);
    form.settle();
    assert_eq!(form.session.phase, SessionPhase::NoServer);
}

#[test]
fn a_revoked_confirmation_ends_the_session_and_the_address_asks_again() {
    let mut form = Form::start();
    form.connect("http://music.example:4533");
    form.core.send(Command::ConfirmPlainHttp);
    form.until("the session", |s| s.phase == SessionPhase::Ready);

    form.core.send(Command::RevokePlainHttp);
    form.until("the setup form", |s| s.phase == SessionPhase::NoServer);
    form.connect("http://music.example:4533");
    form.until("the question again", |s| s.awaiting_plain_http);
    form.settle();
    assert_eq!(form.session.phase, SessionPhase::NoServer);
}

#[test]
fn an_https_address_never_asks() {
    let mut form = Form::start();
    form.connect("https://music.example");
    form.until("the session", |s| s.phase == SessionPhase::Ready);
    assert!(!form.session.awaiting_plain_http);
    assert!(form.pings() >= 1);
}

#[test]
fn an_address_without_a_scheme_is_https_and_never_asks() {
    let mut form = Form::start();
    form.connect("music.example");
    form.until("the session", |s| s.phase == SessionPhase::Ready);
    assert!(!form.session.awaiting_plain_http);
    assert!(!form.session.uses_plain_http);
}

#[test]
fn the_validity_of_an_address_follows_the_connect_rule() {
    assert!(crate::is_valid_address("music.example"));
    assert!(crate::is_valid_address("http://192.0.2.10:4533"));
    assert!(!crate::is_valid_address(""));
    assert!(!crate::is_valid_address("https://"));
    assert!(!crate::is_valid_address("ftp://music.example"));
}
