// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `FreedesktopNotifier` against a fake notification server on a private `dbus-daemon`.
//! The fake server records the `Notify` calls.
//! It sends `ActionInvoked` and `NotificationClosed`.
//! The test never touches the session bus.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_platform::{Notification, NotificationKind, Notifier};
use flutterplay_platform_linux::notify::{FreedesktopNotifier, NotifierConfig};
use zbus::{Connection, OwnedVariant, interface};

const PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start_daemon(dir: &Path) -> (Daemon, String) {
    let socket = dir.join("bus");
    let config = dir.join("bus.conf");
    std::fs::write(
        &config,
        format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            socket.display()
        ),
    )
    .unwrap();
    let daemon = Daemon(
        Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .arg("--nofork")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon must be installed"),
    );
    for _ in 0..200 {
        if socket.exists() {
            return (daemon, format!("unix:path={}", socket.display()));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("dbus-daemon did not create its socket");
}

#[derive(Debug, Clone)]
struct Call {
    app_name: String,
    replaces_id: u32,
    icon: String,
    summary: String,
    body: String,
    actions: Vec<String>,
    hints: HashMap<String, OwnedVariant>,
    timeout: i32,
}

impl Call {
    fn text(&self, key: &str) -> Option<String> {
        String::try_from(self.hints.get(key)?.try_clone().ok()?).ok()
    }

    fn urgency(&self) -> u8 {
        u8::try_from(self.hints["urgency"].try_clone().unwrap()).unwrap()
    }
}

#[derive(Default)]
struct ServerState {
    calls: Vec<Call>,
    next_id: u32,
    markup: bool,
}

struct FakeServer(Arc<Mutex<ServerState>>);

#[interface(name = "org.freedesktop.Notifications")]
impl FakeServer {
    fn get_capabilities(&self) -> Vec<String> {
        let mut caps = vec!["body".to_owned()];
        if self.0.lock().unwrap().markup {
            caps.push("body-markup".to_owned());
        }
        caps
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let mut state = self.0.lock().unwrap();
        let id = if replaces_id != 0 {
            replaces_id
        } else {
            state.next_id += 1;
            state.next_id
        };
        state.calls.push(Call {
            app_name,
            replaces_id,
            icon: app_icon,
            summary,
            body,
            actions,
            hints,
            timeout: expire_timeout,
        });
        id
    }

    fn close_notification(&self, _id: u32) {}

    fn get_server_information(&self) -> (String, String, String, String) {
        ("fake".into(), "test".into(), "1".into(), "1.2".into())
    }
}

struct Fixture {
    _daemon: Daemon,
    address: String,
    dir: tempfile::TempDir,
    state: Arc<Mutex<ServerState>>,
    server: Option<Connection>,
    notifier: FreedesktopNotifier,
}

fn config(dir: &Path) -> NotifierConfig {
    NotifierConfig {
        app_name: "testapp".to_owned(),
        desktop_entry: "org.example.testapp".to_owned(),
        icon_name: "local.arae.flutterplay".to_owned(),
        image_dir: dir.join("covers"),
    }
}

async fn start_server(address: &str, state: &Arc<Mutex<ServerState>>) -> Connection {
    zbus::connection::Builder::address(address)
        .name("org.freedesktop.Notifications")
        .serve_at(PATH, FakeServer(Arc::clone(state)))
        .build()
        .await
        .unwrap()
}

/// The notifier starts first when `with_server` is false. Then no daemon runs.
async fn fixture_with(with_server: bool, markup: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, address) = start_daemon(dir.path());
    let state = Arc::new(Mutex::new(ServerState {
        markup,
        ..Default::default()
    }));
    let server = if with_server {
        Some(start_server(&address, &state).await)
    } else {
        None
    };
    let client = zbus::connection::Builder::address(address.as_str())
        .build()
        .await
        .unwrap();
    let notifier = FreedesktopNotifier::start(&client, config(dir.path()))
        .await
        .unwrap();
    // The notifier owns the connection through its proxy.
    Fixture {
        _daemon: daemon,
        address,
        dir,
        state,
        server,
        notifier,
    }
}

async fn fixture() -> Fixture {
    fixture_with(true, false).await
}

fn note(kind: NotificationKind, title: &str, body: &str) -> Notification {
    Notification {
        kind,
        title: title.to_owned(),
        body: body.to_owned(),
        image_bytes: None,
    }
}

impl Fixture {
    async fn until(&self, condition: impl Fn() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the condition did not hold in 5 seconds");
    }

    async fn calls(&self, count: usize) -> Vec<Call> {
        self.until(|| self.state.lock().unwrap().calls.len() >= count)
            .await;
        self.state.lock().unwrap().calls.clone()
    }

    async fn send(&self, notification: Notification) {
        let count = self.state.lock().unwrap().calls.len();
        self.notifier.notify(notification);
        self.calls(count + 1).await;
    }

    async fn emit(
        &self,
        signal: &str,
        body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
    ) {
        self.server
            .as_ref()
            .unwrap()
            .emit_signal(None::<&str>, PATH, INTERFACE, signal, body)
            .await
            .unwrap();
        // The signal needs time to reach the notifier.
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    fn covers(&self) -> Vec<PathBuf> {
        let mut files: Vec<_> = std::fs::read_dir(self.dir.path().join("covers"))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        files
    }
}

#[tokio::test]
async fn a_song_notification_has_the_fields_of_the_kde_sender() {
    let f = fixture().await;
    f.send(note(
        NotificationKind::Song,
        "Title 1",
        "Artist 1 - Album 1",
    ))
    .await;
    let call = &f.calls(1).await[0];
    assert_eq!(call.app_name, "testapp");
    assert_eq!(call.replaces_id, 0);
    assert_eq!(call.icon, "local.arae.flutterplay");
    assert_eq!(call.summary, "Title 1");
    assert_eq!(call.body, "Artist 1 - Album 1");
    assert!(call.actions.is_empty());
    assert_eq!(call.timeout, -1);
    assert_eq!(call.urgency(), 0);
    assert_eq!(call.text("desktop-entry").unwrap(), "org.example.testapp");
    assert_eq!(call.text("x-kde-appname").unwrap(), "testapp");
    assert_eq!(call.text("x-kde-eventId").unwrap(), "songChanged");
    assert!(!call.hints.contains_key("image-path"));
}

#[tokio::test]
async fn the_kinds_have_the_urgency_the_icon_and_the_event_of_the_notify_file() {
    let f = fixture().await;
    let kinds = [
        (
            NotificationKind::Song,
            0,
            "local.arae.flutterplay",
            "songChanged",
        ),
        (NotificationKind::Error, 1, "dialog-error", "error"),
        (
            NotificationKind::GroupMember,
            0,
            "local.arae.flutterplay",
            "group-member",
        ),
        (
            NotificationKind::GroupSuggestion,
            0,
            "local.arae.flutterplay",
            "group-suggestion",
        ),
        (
            NotificationKind::GroupNotice,
            0,
            "local.arae.flutterplay",
            "group-notice",
        ),
        (
            NotificationKind::GroupError,
            1,
            "dialog-error",
            "group-error",
        ),
    ];
    for (kind, ..) in kinds {
        f.send(note(kind, "t", "b")).await;
    }
    let calls = f.calls(kinds.len()).await;
    for (call, (_, urgency, icon, event)) in calls.iter().zip(kinds) {
        assert_eq!(call.urgency(), urgency, "{event}");
        assert_eq!(call.icon, icon, "{event}");
        assert_eq!(call.text("x-kde-eventId").unwrap(), event);
        assert_eq!(call.replaces_id, 0, "each kind has its own slot");
    }
}

#[tokio::test]
async fn a_notification_of_the_same_kind_replaces_the_one_that_is_still_there() {
    let f = fixture().await;
    f.send(note(NotificationKind::Song, "Title 1", "")).await;
    f.send(note(NotificationKind::Error, "Error", "")).await;
    f.send(note(NotificationKind::Song, "Title 2", "")).await;
    f.send(note(NotificationKind::Song, "Title 3", "")).await;
    let calls = f.calls(4).await;
    assert_eq!(calls[0].replaces_id, 0);
    assert_eq!(calls[1].replaces_id, 0);
    assert_eq!(calls[2].replaces_id, 1); // The id that the server gave to the first song.
    assert_eq!(calls[3].replaces_id, 1);
}

#[tokio::test]
async fn a_closed_notification_is_not_replaced() {
    let f = fixture().await;
    f.send(note(NotificationKind::Song, "Title 1", "")).await;
    // Another id does not matter.
    f.emit("NotificationClosed", &(99_u32, 1_u32)).await;
    f.send(note(NotificationKind::Song, "Title 2", "")).await;
    assert_eq!(f.calls(2).await[1].replaces_id, 1);

    // The user dismisses the notification (reason 2).
    f.emit("NotificationClosed", &(1_u32, 2_u32)).await;
    f.send(note(NotificationKind::Song, "Title 3", "")).await;
    let calls = f.calls(3).await;
    assert_eq!(calls[2].replaces_id, 0);
    assert_eq!(calls[2].summary, "Title 3");

    // The time ends (reason 1). The next notification gets the new id 2, and then replaces it.
    f.emit("NotificationClosed", &(2_u32, 1_u32)).await;
    f.send(note(NotificationKind::Song, "Title 4", "")).await;
    assert_eq!(f.calls(4).await[3].replaces_id, 0);
}

#[tokio::test]
async fn an_action_that_nobody_asked_for_is_ignored() {
    let f = fixture().await;
    f.send(note(NotificationKind::Song, "Title 1", "")).await;
    f.emit("ActionInvoked", &(1_u32, "default")).await;
    f.send(note(NotificationKind::Song, "Title 2", "")).await;
    assert_eq!(f.calls(2).await[1].replaces_id, 1);
}

#[tokio::test]
async fn the_cover_goes_out_as_an_image_file_and_the_file_goes_with_the_notification() {
    let f = fixture().await;
    let png = b"\x89PNG\r\n\x1a\nfirst".to_vec();
    f.send(Notification {
        image_bytes: Some(png.clone()),
        ..note(NotificationKind::Song, "Title 1", "")
    })
    .await;
    let first = f.calls(1).await[0].clone();
    let url = first.text("image-path").unwrap();
    let path = url::Url::parse(&url).unwrap().to_file_path().unwrap();
    assert_eq!(path.extension().unwrap(), "png");
    assert_eq!(std::fs::read(&path).unwrap(), png);

    // A replacement has a new file, and the old file goes.
    f.send(Notification {
        image_bytes: Some(vec![0xff, 0xd8, 1]),
        ..note(NotificationKind::Song, "Title 2", "")
    })
    .await;
    let second = f.calls(2).await[1].clone();
    let second_path = url::Url::parse(&second.text("image-path").unwrap())
        .unwrap()
        .to_file_path()
        .unwrap();
    assert_ne!(second_path, path);
    assert_eq!(second_path.extension().unwrap(), "jpg");
    f.until(|| !path.exists()).await;
    assert_eq!(f.covers(), std::slice::from_ref(&second_path));

    // A replacement without a cover has no image, and the old file goes.
    f.send(note(NotificationKind::Song, "Title 3", "")).await;
    assert!(!f.calls(3).await[2].hints.contains_key("image-path"));
    f.until(|| !second_path.exists()).await;

    // A closed notification takes its file.
    f.send(Notification {
        image_bytes: Some(vec![1, 2]),
        ..note(NotificationKind::Song, "Title 4", "")
    })
    .await;
    assert_eq!(f.covers().len(), 1);
    f.emit("NotificationClosed", &(1_u32, 2_u32)).await;
    assert!(f.covers().is_empty());
}

#[tokio::test]
async fn the_files_go_when_the_notifier_drops() {
    let f = fixture().await;
    f.send(Notification {
        image_bytes: Some(vec![1, 2]),
        ..note(NotificationKind::Song, "Title 1", "")
    })
    .await;
    assert_eq!(f.covers().len(), 1);
    let covers_dir = f.dir.path().join("covers");
    drop(f.notifier);
    for _ in 0..200 {
        if std::fs::read_dir(&covers_dir).unwrap().next().is_none() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the cover file is still there");
}

#[tokio::test]
async fn the_body_is_escaped_only_for_a_server_with_markup() {
    let plain = fixture_with(true, false).await;
    plain
        .send(note(NotificationKind::Song, "A & B", "x < y & z"))
        .await;
    let call = &plain.calls(1).await[0];
    assert_eq!(call.summary, "A & B");
    assert_eq!(call.body, "x < y & z");

    let markup = fixture_with(true, true).await;
    markup
        .send(note(NotificationKind::Song, "A & B", "x < y & z"))
        .await;
    let call = &markup.calls(1).await[0];
    assert_eq!(call.summary, "A & B");
    assert_eq!(call.body, "x &lt; y &amp; z");
}

#[tokio::test]
async fn a_missing_server_loses_the_notification_and_the_worker_goes_on() {
    let mut f = fixture_with(false, false).await;
    f.notifier.notify(note(NotificationKind::Song, "Lost", ""));
    tokio::time::sleep(Duration::from_millis(300)).await;

    f.server = Some(start_server(&f.address, &f.state).await);
    f.send(note(NotificationKind::Song, "Found", "")).await;
    let calls = f.calls(1).await;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].summary, "Found");
    assert_eq!(calls[0].replaces_id, 0);
}
