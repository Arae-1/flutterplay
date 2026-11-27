// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `PortalShortcuts` on a private `dbus-daemon`.
//! A fake portal answers the Request/Response handshake.
//! It sends the signals `Activated`, `Deactivated`, and `ShortcutsChanged`.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Bus, eventually};
use flutterplay_platform::{GLOBAL_ACTIONS, ShortcutActivation, ShortcutBinding, Shortcuts};
use flutterplay_platform_linux::portal_shortcuts::{
    PORTAL_INTERFACE, PORTAL_PATH, PORTAL_SERVICE, PortalError, PortalShortcuts,
};
use tokio::sync::mpsc;
use zbus::message::Header;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant, interface};

type Info = HashMap<String, OwnedVariant>;
type Options = HashMap<String, OwnedVariant>;

/// A call that the fake portal got.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    CreateSession,
    /// The shortcuts: the identifier, the description, and the preferred trigger.
    Bind(Vec<(String, String, Option<String>)>),
    List,
    Configure,
}

struct PortalState {
    version: u32,
    calls: Vec<Call>,
    /// The trigger of each action that the user has. The value is the text for the user.
    triggers: BTreeMap<String, String>,
    /// The desktop accepts a preferred trigger for an action that has none.
    honor_preferred: bool,
    /// The code of the answer: 0 is success, 1 is cancelled.
    response_code: u32,
    session: Option<String>,
}

type Shared = Arc<Mutex<PortalState>>;

struct FakePortal(Shared);

fn text(options: &Options, name: &str) -> Option<String> {
    options
        .get(name)
        .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
}

fn unique_part(header: &Header<'_>) -> String {
    header
        .sender()
        .expect("the call has a sender")
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_")
}

fn owned(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).unwrap()
}

/// The list of shortcuts in the answer: the identifier, the description, and the trigger.
fn shortcut_list(state: &PortalState, ids: &[String]) -> Variant<'static> {
    let list: Vec<(String, HashMap<String, Variant<'static>>)> = ids
        .iter()
        .map(|id| {
            let mut info = HashMap::from([(
                "description".to_owned(),
                Variant::from(format!("text of {id}")),
            )]);
            if let Some(trigger) = state.triggers.get(id) {
                info.insert(
                    "trigger_description".to_owned(),
                    Variant::from(trigger.clone()),
                );
            }
            (id.clone(), info)
        })
        .collect();
    Variant::from(list)
}

/// Send the signal `Response` of a request, as the portal does after the method returned.
fn respond(connection: &Connection, path: String, code: u32, results: Options) {
    let connection = connection.clone();
    tokio::spawn(async move {
        connection
            .emit_signal(
                None::<&str>,
                path,
                "org.freedesktop.portal.Request",
                "Response",
                &(code, results),
            )
            .await
            .unwrap();
    });
}

#[interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl FakePortal {
    async fn create_session(
        &self,
        options: Options,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> OwnedObjectPath {
        let sender = unique_part(&header);
        let token = text(&options, "handle_token").unwrap();
        let session = format!(
            "/org/freedesktop/portal/desktop/session/{sender}/{}",
            text(&options, "session_handle_token").unwrap()
        );
        let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let code = {
            let mut state = self.0.lock().unwrap();
            state.calls.push(Call::CreateSession);
            state.session = Some(session.clone());
            state.response_code
        };
        let results = HashMap::from([("session_handle".to_owned(), owned(Variant::from(session)))]);
        respond(connection, request.clone(), code, results);
        OwnedObjectPath::try_from(request).unwrap()
    }

    async fn bind_shortcuts(
        &self,
        _session: OwnedObjectPath,
        shortcuts: Vec<(String, Info)>,
        _parent_window: &str,
        options: Options,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> OwnedObjectPath {
        let request = format!(
            "/org/freedesktop/portal/desktop/request/{}/{}",
            unique_part(&header),
            text(&options, "handle_token").unwrap()
        );
        let mut seen = Vec::new();
        let mut ids = Vec::new();
        let (results, code) = {
            let mut state = self.0.lock().unwrap();
            for (id, info) in &shortcuts {
                let description = text(info, "description").unwrap();
                let preferred = text(info, "preferred_trigger");
                if let Some(preferred) = &preferred
                    && state.honor_preferred
                    && !state.triggers.contains_key(id)
                {
                    state.triggers.insert(id.clone(), preferred.clone());
                }
                seen.push((id.clone(), description, preferred));
                ids.push(id.clone());
            }
            state.calls.push(Call::Bind(seen));
            let code = state.response_code;
            let list = shortcut_list(&state, &ids);
            (HashMap::from([("shortcuts".to_owned(), owned(list))]), code)
        };
        respond(connection, request.clone(), code, results);
        OwnedObjectPath::try_from(request).unwrap()
    }

    async fn list_shortcuts(
        &self,
        _session: OwnedObjectPath,
        options: Options,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> OwnedObjectPath {
        let request = format!(
            "/org/freedesktop/portal/desktop/request/{}/{}",
            unique_part(&header),
            text(&options, "handle_token").unwrap()
        );
        let results = {
            let mut state = self.0.lock().unwrap();
            state.calls.push(Call::List);
            let ids: Vec<String> = state.triggers.keys().cloned().collect();
            HashMap::from([("shortcuts".to_owned(), owned(shortcut_list(&state, &ids)))])
        };
        respond(connection, request.clone(), 0, results);
        OwnedObjectPath::try_from(request).unwrap()
    }

    fn configure_shortcuts(
        &self,
        _session: OwnedObjectPath,
        _parent_window: &str,
        _options: Options,
    ) {
        self.0.lock().unwrap().calls.push(Call::Configure);
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        self.0.lock().unwrap().version
    }
}

struct Other;

#[interface(name = "org.example.Other")]
impl Other {}

struct Setup {
    bus: Bus,
    /// The connection of the fake portal.
    portal: Connection,
    state: Shared,
}

/// A bus with a fake portal on it.
async fn setup() -> Setup {
    let bus = Bus::start();
    let state = Arc::new(Mutex::new(PortalState {
        version: 2,
        calls: Vec::new(),
        triggers: BTreeMap::new(),
        honor_preferred: true,
        response_code: 0,
        session: None,
    }));
    let portal = bus.connect().await;
    portal
        .object_server()
        .at(PORTAL_PATH, FakePortal(Arc::clone(&state)))
        .await
        .unwrap();
    portal.request_name(PORTAL_SERVICE).await.unwrap();
    Setup { bus, portal, state }
}

impl Setup {
    async fn shortcuts(&self) -> PortalShortcuts {
        PortalShortcuts::start(self.bus.connect().await).await
    }

    fn calls(&self) -> Vec<Call> {
        self.state.lock().unwrap().calls.clone()
    }

    fn session(&self) -> String {
        self.state.lock().unwrap().session.clone().unwrap()
    }

    /// Send `Activated` or `Deactivated` for a session.
    async fn press(&self, session: &str, id: &str, pressed: bool, timestamp: u64) {
        let name = if pressed { "Activated" } else { "Deactivated" };
        self.portal
            .emit_signal(
                None::<&str>,
                PORTAL_PATH,
                PORTAL_INTERFACE,
                name,
                &(
                    OwnedObjectPath::try_from(session).unwrap(),
                    id,
                    timestamp,
                    Options::new(),
                ),
            )
            .await
            .unwrap();
    }

    /// Send `ShortcutsChanged` with one shortcut for a session.
    async fn change(&self, session: &str, id: &str, trigger: &str) {
        let info = HashMap::from([(
            "trigger_description".to_owned(),
            Variant::from(trigger.to_owned()),
        )]);
        self.portal
            .emit_signal(
                None::<&str>,
                PORTAL_PATH,
                PORTAL_INTERFACE,
                "ShortcutsChanged",
                &(
                    OwnedObjectPath::try_from(session).unwrap(),
                    vec![(id.to_owned(), info)],
                ),
            )
            .await
            .unwrap();
    }
}

fn changes(shortcuts: &PortalShortcuts) -> mpsc::UnboundedReceiver<ShortcutBinding> {
    let (sender, receiver) = mpsc::unbounded_channel();
    shortcuts.set_change_handler(Some(Arc::new(move |binding| {
        let _ = sender.send(binding);
    })));
    receiver
}

async fn next<T>(receiver: &mut mpsc::UnboundedReceiver<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), receiver.recv())
        .await
        .expect("an event in five seconds")
        .expect("the channel is open")
}

async fn register_all(shortcuts: &PortalShortcuts) {
    for (id, label) in GLOBAL_ACTIONS {
        shortcuts.register(id, label).await.unwrap();
    }
}

// C++ case `withoutTheServiceNothingIsRegistered` (tst_globalshortcuts).
#[tokio::test(flavor = "multi_thread")]
async fn without_the_portal_nothing_is_registered() {
    let bus = Bus::start();
    let shortcuts = PortalShortcuts::start(bus.connect().await).await;
    assert!(!shortcuts.is_available());
    assert_eq!(shortcuts.portal_version(), 0);
    shortcuts.register_action("playPause", "Play/Pause");
    assert!(!shortcuts.set_shortcut("playPause", "Meta+P"));
    assert_eq!(shortcuts.shortcut("playPause"), "");
    assert!(matches!(
        shortcuts.register("playPause", "Play/Pause").await,
        Err(PortalError::Unavailable)
    ));
}

// A portal that has no `GlobalShortcuts` interface is not available.
#[tokio::test(flavor = "multi_thread")]
async fn a_portal_without_the_interface_is_not_available() {
    let bus = Bus::start();
    let other = bus.connect().await;
    // A connection answers calls after its object server has started.
    other.object_server().at("/other", Other).await.unwrap();
    other.request_name(PORTAL_SERVICE).await.unwrap();
    assert!(
        !PortalShortcuts::start(bus.connect().await)
            .await
            .is_available()
    );
}

// C++ case `theActionsHaveTheNamesAndTextsAndNoKey`.
#[tokio::test(flavor = "multi_thread")]
async fn the_session_and_the_actions_reach_the_portal_with_no_key() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    assert!(shortcuts.is_available());
    assert_eq!(shortcuts.portal_version(), 2);
    assert_eq!(setup.calls(), [Call::CreateSession]);

    register_all(&shortcuts).await;
    let calls = setup.calls();
    let Call::Bind(last) = calls.last().unwrap() else {
        panic!("the last call is a bind");
    };
    let expected: Vec<_> = GLOBAL_ACTIONS
        .iter()
        .map(|(id, label)| (id.to_string(), label.to_string(), None))
        .collect();
    assert_eq!(*last, expected);
    assert_eq!(last.len(), 11);
    for (id, _) in GLOBAL_ACTIONS {
        assert_eq!(shortcuts.shortcut(id), "");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_trait_registration_binds_in_the_background() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    shortcuts.register_action("next", "Next Song");
    eventually(|| {
        setup
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Bind(list) if list.len() == 1))
            .then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trigger_from_an_earlier_run_is_read_at_registration() {
    let setup = setup().await;
    setup
        .state
        .lock()
        .unwrap()
        .triggers
        .insert("next".to_owned(), "Meta+N".to_owned());
    let shortcuts = setup.shortcuts().await;
    let mut changed = changes(&shortcuts);
    register_all(&shortcuts).await;
    assert_eq!(shortcuts.shortcut("next"), "Meta+N");
    assert_eq!(
        next(&mut changed).await,
        ShortcutBinding {
            action_id: "next".to_owned(),
            sequence: "Meta+N".to_owned()
        }
    );
    // A second registration brings the same trigger, so no second report comes.
    register_all(&shortcuts).await;
    assert!(changed.try_recv().is_err());
}

// C++ case `globalShortcutsCanBeReadSetClearedAndReset`, the set part.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_shortcut_goes_to_the_portal_as_a_preferred_trigger() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    let mut changed = changes(&shortcuts);
    register_all(&shortcuts).await;

    shortcuts.bind("playPause", "Meta+P").await.unwrap();
    let Some(Call::Bind(list)) = setup.calls().pop() else {
        panic!("the last call is a bind");
    };
    let entry = list.iter().find(|(id, ..)| id == "playPause").unwrap();
    assert_eq!(entry.2.as_deref(), Some("LOGO+p"));
    assert!(
        list.iter()
            .filter(|(id, ..)| id != "playPause")
            .all(|(.., p)| p.is_none())
    );
    assert_eq!(shortcuts.shortcut("playPause"), "LOGO+p");
    assert_eq!(next(&mut changed).await.action_id, "playPause");

    // The desktop keeps the trigger that the user has: the request has no effect.
    shortcuts.bind("playPause", "Ctrl+Alt+Q").await.unwrap();
    assert_eq!(shortcuts.shortcut("playPause"), "LOGO+p");
    assert!(changed.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn set_shortcut_does_not_wait_and_reports_by_the_change_handler() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    let mut changed = changes(&shortcuts);
    assert!(
        !shortcuts.set_shortcut("playPause", "Meta+P"),
        "the action is not registered"
    );
    shortcuts.register("playPause", "Play/Pause").await.unwrap();
    assert!(
        !shortcuts.set_shortcut("playPause", ""),
        "the portal cannot clear a trigger"
    );
    assert!(!shortcuts.set_shortcut("unknown", "Meta+P"));
    assert!(shortcuts.set_shortcut("playPause", "Meta+P"));
    assert_eq!(
        next(&mut changed).await,
        ShortcutBinding {
            action_id: "playPause".to_owned(),
            sequence: "LOGO+p".to_owned()
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_request_keeps_the_state() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    shortcuts.register("playPause", "Play/Pause").await.unwrap();
    setup.state.lock().unwrap().response_code = 1;
    assert!(matches!(
        shortcuts.bind("playPause", "Meta+P").await,
        Err(PortalError::Cancelled)
    ));
    setup.state.lock().unwrap().response_code = 2;
    assert!(matches!(
        shortcuts.bind("playPause", "Meta+P").await,
        Err(PortalError::Failed(2))
    ));
    assert_eq!(shortcuts.shortcut("playPause"), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_the_portal_refuses_is_not_available() {
    let setup = setup().await;
    setup.state.lock().unwrap().response_code = 1;
    assert!(!setup.shortcuts().await.is_available());
}

// C++ case `globalShortcutsCanBeReadSetClearedAndReset`, the external change part.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_by_the_desktop_updates_the_shortcut_and_is_reported() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    let mut changed = changes(&shortcuts);
    register_all(&shortcuts).await;

    setup.change(&setup.session(), "next", "Meta+N").await;
    assert_eq!(next(&mut changed).await.sequence, "Meta+N");
    assert_eq!(shortcuts.shortcut("next"), "Meta+N");

    // The user clears the shortcut in the settings of the desktop.
    setup.change(&setup.session(), "next", "").await;
    assert_eq!(next(&mut changed).await.sequence, "");
    assert_eq!(shortcuts.shortcut("next"), "");

    // A change of another session does nothing.
    setup
        .change(
            "/org/freedesktop/portal/desktop/session/other",
            "next",
            "Meta+X",
        )
        .await;
    setup.change(&setup.session(), "previous", "Meta+B").await;
    assert_eq!(next(&mut changed).await.action_id, "previous");
    assert_eq!(shortcuts.shortcut("next"), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_and_a_release_reach_the_activation_handler() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    let (sender, mut activations) = mpsc::unbounded_channel();
    shortcuts.set_activation_handler(Some(Arc::new(move |activation: ShortcutActivation| {
        let _ = sender.send(activation);
    })));
    register_all(&shortcuts).await;

    setup
        .press(
            "/org/freedesktop/portal/desktop/session/other",
            "next",
            true,
            1,
        )
        .await;
    setup.press(&setup.session(), "next", true, 1_234).await;
    setup.press(&setup.session(), "next", false, 1_300).await;
    assert_eq!(
        next(&mut activations).await,
        ShortcutActivation {
            action_id: "next".to_owned(),
            pressed: true,
            timestamp_ms: 1_234
        }
    );
    assert_eq!(
        next(&mut activations).await,
        ShortcutActivation {
            action_id: "next".to_owned(),
            pressed: false,
            timestamp_ms: 1_300
        }
    );
    assert!(activations.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn refresh_reads_the_list_of_the_portal() {
    let setup = setup().await;
    let shortcuts = setup.shortcuts().await;
    let mut changed = changes(&shortcuts);
    register_all(&shortcuts).await;
    setup
        .state
        .lock()
        .unwrap()
        .triggers
        .insert("stop".to_owned(), "Meta+S".to_owned());
    shortcuts.refresh().await.unwrap();
    assert!(setup.calls().contains(&Call::List));
    assert_eq!(shortcuts.shortcut("stop"), "Meta+S");
    assert_eq!(next(&mut changed).await.action_id, "stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn configure_needs_portal_version_two() {
    let current = setup().await;
    let shortcuts = current.shortcuts().await;
    assert!(shortcuts.configure().await.unwrap());
    assert!(current.calls().contains(&Call::Configure));

    let old = setup().await;
    old.state.lock().unwrap().version = 1;
    let shortcuts = old.shortcuts().await;
    assert!(!shortcuts.configure().await.unwrap());
    assert!(!old.calls().contains(&Call::Configure));
}
