// SPDX-License-Identifier: GPL-3.0-or-later
//! Global shortcuts on the XDG GlobalShortcuts portal (`org.freedesktop.portal.GlobalShortcuts`),
//! on zbus.
//!
//! This module replaces `KdeShortcutRegistry` (kglobalaccel) of the C++ application.
//! The portal works for every desktop that has a portal backend.
//! It is not only for KDE.
//!
//! The steps follow the portal specification:
//!
//! 1. `CreateSession` makes a session. The answer comes as the signal `Response` of a request object.
//!    The client subscribes to the signal before the call. The portal can answer at once.
//! 2. `ListShortcuts` reads the shortcuts that the user bound in an earlier run.
//! 3. `BindShortcuts` tells the portal the actions and their texts. The portal can ask the user.
//! 4. The signals `Activated`, `Deactivated`, and `ShortcutsChanged` tell the application what
//!    the user does.
//!
//! Differences from `kglobalaccel`, which the callers shall know:
//!
//! * The portal has no call that sets or clears a shortcut.
//!   `set_shortcut` sends the sequence as the preferred trigger.
//!   The desktop can ignore it for an action that has a trigger already.
//!   The result comes by the change handler. So `set_shortcut` does not wait.
//! * The text of an active shortcut is the `trigger_description` of the portal. It is a text for
//!   the user, and its format depends on the desktop.
//! * `configure` opens the dialog of the desktop (portal version 2) where the user changes or
//!   clears the shortcuts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use flutterplay_platform::{ShortcutActivation, ShortcutBinding, Shortcuts};
use futures_util::StreamExt;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use zbus::message::Type as MessageType;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

/// The service name of the portal.
pub const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
/// The object path of the portal.
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// The interface of the portal for global shortcuts.
pub const PORTAL_INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";

/// The time that `start` waits for the portal.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// Number that makes the tokens of each call in one process different.
static TOKEN_COUNTER: AtomicU32 = AtomicU32::new(1);

/// An error of a call to the portal.
#[derive(Debug, thiserror::Error)]
pub enum PortalError {
    /// The bus has no portal with the interface, or the portal has no session.
    #[error("the global shortcuts portal is not available")]
    Unavailable,
    /// The user or the desktop ended the request (response code 1).
    #[error("the request was cancelled")]
    Cancelled,
    /// The request failed (response code 2 or more).
    #[error("the request failed with the code {0}")]
    Failed(u32),
    /// A D-Bus call failed, or an answer has a wrong format.
    #[error("D-Bus error: {0}")]
    Bus(#[from] zbus::Error),
}

/// Make the trigger text of the portal ("shortcuts" specification: `CTRL+ALT+a`, `LOGO+p`) from a
/// portable key sequence of Qt (`Ctrl+Alt+A`, `Meta+P`). An empty sequence gives an empty text.
pub fn portal_trigger(sequence: &str) -> String {
    let sequence = sequence.trim();
    if sequence.is_empty() {
        return String::new();
    }
    // A key that is the plus sign ends the text with "+".
    let (modifiers, key) = match sequence.strip_suffix('+') {
        Some(head) => (head.strip_suffix('+').unwrap_or(head), "plus"),
        None => match sequence.rsplit_once('+') {
            Some((head, key)) => (head, key),
            None => ("", sequence),
        },
    };
    let mut parts: Vec<String> = modifiers
        .split('+')
        .filter(|part| !part.is_empty())
        .map(|modifier| match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "CTRL".to_owned(),
            "alt" => "ALT".to_owned(),
            "shift" => "SHIFT".to_owned(),
            "meta" | "super" | "logo" => "LOGO".to_owned(),
            other => other.to_ascii_uppercase(),
        })
        .collect();
    parts.push(portal_key(key));
    parts.join("+")
}

/// The XKB name of a key from its portable name in Qt.
fn portal_key(key: &str) -> String {
    let mapped = match key.to_ascii_lowercase().as_str() {
        "space" => "space",
        "esc" | "escape" => "Escape",
        "return" | "enter" => "Return",
        "del" | "delete" => "Delete",
        "ins" | "insert" => "Insert",
        "pgup" | "pageup" => "Prior",
        "pgdown" | "pagedown" => "Next",
        "backspace" => "BackSpace",
        "tab" => "Tab",
        "home" => "Home",
        "end" => "End",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "media play" => "XF86AudioPlay",
        "media pause" => "XF86AudioPause",
        "media stop" => "XF86AudioStop",
        "media next" => "XF86AudioNext",
        "media previous" => "XF86AudioPrev",
        "volume up" => "XF86AudioRaiseVolume",
        "volume down" => "XF86AudioLowerVolume",
        "volume mute" => "XF86AudioMute",
        _ => "",
    };
    if !mapped.is_empty() {
        mapped.to_owned()
    } else if key.chars().count() == 1 {
        key.to_lowercase()
    } else {
        key.to_owned()
    }
}

#[derive(Default)]
struct State {
    /// The registered actions in the order of registration: the identifier and the text.
    actions: Vec<(String, String)>,
    /// The active trigger of each action that has one.
    triggers: HashMap<String, String>,
    bind_scheduled: bool,
    change_handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>,
    activation_handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
}

struct Inner {
    connection: Connection,
    /// The session of the portal. `None` when the portal is not available.
    session: Option<OwnedObjectPath>,
    version: u32,
    state: Mutex<State>,
    /// One call of `BindShortcuts` at a time, so that the answers keep their order.
    bind_lock: tokio::sync::Mutex<()>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A text for a handle token or a session token: letters, digits, and underscores only.
fn new_token(prefix: &str) -> String {
    format!(
        "{prefix}_{}_{}",
        std::process::id(),
        TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// The path of the request object of a token (the portal specification).
fn request_path(connection: &Connection, token: &str) -> Result<String, PortalError> {
    let name = connection.unique_name().ok_or(PortalError::Unavailable)?;
    let sender = name.as_str().trim_start_matches(':').replace('.', "_");
    Ok(format!(
        "/org/freedesktop/portal/desktop/request/{sender}/{token}"
    ))
}

type Results = HashMap<String, OwnedVariant>;
type ShortcutList = Vec<(String, HashMap<String, OwnedVariant>)>;

/// Wait for the signal `Response` of the request with `token`. `call` is the call of the portal method.
/// The function subscribes before it runs the call. The portal can answer at once.
async fn portal_request(
    connection: &Connection,
    token: &str,
    call: impl Future<Output = zbus::Result<zbus::Message>>,
) -> Result<Results, PortalError> {
    let path = request_path(connection, token)?;
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(REQUEST_INTERFACE)
        .member("Response")
        .path(path.as_str())
        .build()?;
    let mut responses = MessageStream::for_match_rule(rule, connection, None).await?;
    call.await?;
    let message = responses.next().await.ok_or(PortalError::Unavailable)??;
    let (code, results): (u32, Results) = message.body().deserialize()?;
    match code {
        0 => Ok(results),
        1 => Err(PortalError::Cancelled),
        other => Err(PortalError::Failed(other)),
    }
}

/// The text of a string that the portal sends as a string or as an object path.
fn text_of(value: &OwnedVariant) -> Option<String> {
    if let Ok(text) = String::try_from(value.try_clone().ok()?) {
        return Some(text);
    }
    OwnedObjectPath::try_from(value.try_clone().ok()?)
        .ok()
        .map(|path| path.as_str().to_owned())
}

/// The global shortcuts of the application on the portal.
///
/// Create it with `PortalShortcuts::start` inside a tokio runtime.
/// The handlers run on a task of the runtime. The owner of a handler moves the event to its own thread.
pub struct PortalShortcuts {
    inner: Arc<Inner>,
    handle: Handle,
    tasks: Vec<JoinHandle<()>>,
}

impl PortalShortcuts {
    /// Look for the portal on `connection` and make a session.
    /// When the portal has no `GlobalShortcuts` interface, or the session fails, the value is not available.
    /// Every call does nothing. `is_available` returns false.
    pub async fn start(connection: Connection) -> Self {
        let handle = Handle::current();
        // A portal that does not answer is the same as no portal.
        let opened = tokio::time::timeout(START_TIMEOUT, Self::open_session(&connection)).await;
        let (session, version) = match opened {
            Ok(Ok((session, version))) => (Some(session), version),
            Ok(Err(_)) | Err(_) => (None, 0),
        };
        let inner = Arc::new(Inner {
            connection: connection.clone(),
            session,
            version,
            state: Mutex::default(),
            bind_lock: tokio::sync::Mutex::new(()),
        });
        let mut tasks = Vec::new();
        if inner.session.is_some()
            && let Ok(task) = Self::listen(&inner).await
        {
            tasks.push(task);
        }
        Self {
            inner,
            handle,
            tasks,
        }
    }

    async fn open_session(connection: &Connection) -> Result<(OwnedObjectPath, u32), PortalError> {
        let version: OwnedVariant = connection
            .call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(PORTAL_INTERFACE, "version"),
            )
            .await?
            .body()
            .deserialize()?;
        let version = u32::try_from(version)?;

        let token = new_token("flutterplay");
        let session_token = new_token("flutterplay_session");
        let options: HashMap<&str, Variant<'_>> = HashMap::from([
            ("handle_token", Variant::from(token.as_str())),
            (
                "session_handle_token",
                Variant::from(session_token.as_str()),
            ),
        ]);
        let results = portal_request(
            connection,
            &token,
            connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(PORTAL_INTERFACE),
                "CreateSession",
                &(options,),
            ),
        )
        .await?;
        let handle = results
            .get("session_handle")
            .and_then(text_of)
            .ok_or(PortalError::Unavailable)?;
        let session = OwnedObjectPath::try_from(handle)?;
        Ok((session, version))
    }

    /// Start the task that reads the signals of the portal.
    async fn listen(inner: &Arc<Inner>) -> Result<JoinHandle<()>, PortalError> {
        // One stream for all three signals keeps their order.
        let rule = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .interface(PORTAL_INTERFACE)
            .path(PORTAL_PATH)
            .build()?;
        let mut signals = MessageStream::for_match_rule(rule, &inner.connection, None).await?;
        let inner = Arc::clone(inner);
        Ok(tokio::spawn(async move {
            while let Some(Ok(message)) = signals.next().await {
                let header = message.header();
                let Some(member) = header.member().map(|member| member.as_str().to_owned()) else {
                    continue;
                };
                let body = message.body();
                match member.as_str() {
                    "Activated" | "Deactivated" => {
                        if let Ok((session, id, timestamp, _)) =
                            body.deserialize::<(OwnedObjectPath, String, u64, Results)>()
                        {
                            inner.activate(&session, id, member == "Activated", timestamp);
                        }
                    }
                    "ShortcutsChanged" => {
                        if let Ok((session, list)) =
                            body.deserialize::<(OwnedObjectPath, ShortcutList)>()
                            && Some(&session) == inner.session.as_ref()
                        {
                            inner.apply(&list);
                        }
                    }
                    _ => {}
                }
            }
        }))
    }

    /// The version of the portal interface, or 0 when the portal is not available.
    pub fn portal_version(&self) -> u32 {
        self.inner.version
    }

    /// Register an action and send all registered actions to the portal.
    /// The portal can ask the user. The call ends when the portal answers.
    /// The change handler gets every trigger that the answer reports for the first time.
    pub async fn register(&self, action_id: &str, description: &str) -> Result<(), PortalError> {
        {
            let mut state = lock(&self.inner.state);
            match state.actions.iter_mut().find(|(id, _)| id == action_id) {
                Some(entry) => entry.1 = description.to_owned(),
                None => state
                    .actions
                    .push((action_id.to_owned(), description.to_owned())),
            }
        }
        self.inner.bind(None).await
    }

    /// Ask the portal for the shortcut `sequence` (portable text) for an action.
    /// The portal can ignore the request. So read the result with `shortcut` or the change handler.
    /// An empty sequence asks for no trigger.
    pub async fn bind(&self, action_id: &str, sequence: &str) -> Result<(), PortalError> {
        self.inner
            .bind(Some((action_id.to_owned(), portal_trigger(sequence))))
            .await
    }

    /// Read the shortcuts from the portal (`ListShortcuts`) and report the changes.
    pub async fn refresh(&self) -> Result<(), PortalError> {
        let session = self.inner.session.clone().ok_or(PortalError::Unavailable)?;
        let token = new_token("flutterplay");
        let options: HashMap<&str, Variant<'_>> =
            HashMap::from([("handle_token", Variant::from(token.as_str()))]);
        let results = portal_request(
            &self.inner.connection,
            &token,
            self.inner.connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(PORTAL_INTERFACE),
                "ListShortcuts",
                &(&session, options),
            ),
        )
        .await?;
        self.inner.apply_results(&results);
        Ok(())
    }

    /// Open the dialog of the desktop where the user changes the shortcuts (portal version 2).
    /// Return false when the portal is older.
    pub async fn configure(&self) -> Result<bool, PortalError> {
        let session = self.inner.session.clone().ok_or(PortalError::Unavailable)?;
        if self.inner.version < 2 {
            return Ok(false);
        }
        let options: HashMap<&str, Variant<'_>> = HashMap::new();
        self.inner
            .connection
            .call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(PORTAL_INTERFACE),
                "ConfigureShortcuts",
                &(&session, "", options),
            )
            .await?;
        Ok(true)
    }
}

impl Inner {
    /// Call `BindShortcuts` with all registered actions. `preferred` is an action and its trigger.
    async fn bind(&self, preferred: Option<(String, String)>) -> Result<(), PortalError> {
        let session = self.session.clone().ok_or(PortalError::Unavailable)?;
        let _turn = self.bind_lock.lock().await;
        let shortcuts: Vec<(String, HashMap<&str, Variant<'_>>)> = {
            let state = lock(&self.state);
            if let Some((id, _)) = &preferred
                && !state.actions.iter().any(|(known, _)| known == id)
            {
                return Err(PortalError::Failed(u32::MAX));
            }
            state
                .actions
                .iter()
                .map(|(id, description)| {
                    let mut info =
                        HashMap::from([("description", Variant::from(description.clone()))]);
                    if let Some((target, trigger)) = &preferred
                        && target == id
                        && !trigger.is_empty()
                    {
                        info.insert("preferred_trigger", Variant::from(trigger.clone()));
                    }
                    (id.clone(), info)
                })
                .collect()
        };
        let token = new_token("flutterplay");
        let options: HashMap<&str, Variant<'_>> =
            HashMap::from([("handle_token", Variant::from(token.as_str()))]);
        let results = portal_request(
            &self.connection,
            &token,
            self.connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(PORTAL_INTERFACE),
                "BindShortcuts",
                &(&session, shortcuts, "", options),
            ),
        )
        .await?;
        self.apply_results(&results);
        Ok(())
    }

    fn apply_results(&self, results: &Results) {
        if let Some(list) = results
            .get("shortcuts")
            .and_then(|value| ShortcutList::try_from(value.try_clone().ok()?).ok())
        {
            self.apply(&list);
        }
    }

    /// Store the triggers of a list and report the changes.
    fn apply(&self, list: &ShortcutList) {
        let mut changed = Vec::new();
        let handler = {
            let mut state = lock(&self.state);
            for (id, info) in list {
                let trigger = info
                    .get("trigger_description")
                    .and_then(text_of)
                    .unwrap_or_default();
                let old = state.triggers.get(id).cloned().unwrap_or_default();
                if old != trigger {
                    state.triggers.insert(id.clone(), trigger.clone());
                    changed.push(ShortcutBinding {
                        action_id: id.clone(),
                        sequence: trigger,
                    });
                }
            }
            state.change_handler.clone()
        };
        if let Some(handler) = handler {
            for binding in changed {
                handler(binding);
            }
        }
    }

    fn activate(&self, session: &OwnedObjectPath, id: String, pressed: bool, timestamp: u64) {
        if Some(session) != self.session.as_ref() {
            return;
        }
        let handler = lock(&self.state).activation_handler.clone();
        if let Some(handler) = handler {
            handler(ShortcutActivation {
                action_id: id,
                pressed,
                timestamp_ms: timestamp,
            });
        }
    }
}

impl Drop for PortalShortcuts {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

impl Shortcuts for PortalShortcuts {
    fn is_available(&self) -> bool {
        self.inner.session.is_some()
    }

    fn register_action(&self, action_id: &str, description: &str) {
        if !self.is_available() {
            return;
        }
        let should_spawn = {
            let mut state = lock(&self.inner.state);
            match state.actions.iter_mut().find(|(id, _)| id == action_id) {
                Some(entry) => entry.1 = description.to_owned(),
                None => state
                    .actions
                    .push((action_id.to_owned(), description.to_owned())),
            }
            if state.bind_scheduled {
                false
            } else {
                state.bind_scheduled = true;
                true
            }
        };
        if should_spawn {
            let inner = Arc::clone(&self.inner);
            self.handle.spawn(async move {
                tokio::time::sleep(Duration::from_millis(10)).await;
                lock(&inner.state).bind_scheduled = false;
                let _ = inner.bind(None).await;
            });
        }
    }

    fn shortcut(&self, action_id: &str) -> String {
        lock(&self.inner.state)
            .triggers
            .get(action_id)
            .cloned()
            .unwrap_or_default()
    }

    fn set_shortcut(&self, action_id: &str, sequence: &str) -> bool {
        let clearing = sequence.trim().is_empty();
        let trigger = if clearing {
            String::new()
        } else {
            portal_trigger(sequence)
        };
        let known = lock(&self.inner.state)
            .actions
            .iter()
            .any(|(id, _)| id == action_id);
        if !self.is_available() || !known || (!clearing && trigger.is_empty()) {
            return false;
        }
        let inner = Arc::clone(&self.inner);
        let action_id = action_id.to_owned();
        self.handle.spawn(async move {
            let _ = inner.bind(Some((action_id, trigger))).await;
        });
        true
    }

    fn set_change_handler(&self, handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>) {
        lock(&self.inner.state).change_handler = handler;
    }

    fn set_activation_handler(
        &self,
        handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
    ) {
        lock(&self.inner.state).activation_handler = handler;
    }
}

#[cfg(test)]
mod tests {
    use super::portal_trigger;

    #[test]
    fn a_portable_sequence_becomes_a_trigger_of_the_portal() {
        assert_eq!(portal_trigger(""), "");
        assert_eq!(portal_trigger("  "), "");
        assert_eq!(portal_trigger("Meta+P"), "LOGO+p");
        assert_eq!(portal_trigger("Ctrl+Alt+Shift+A"), "CTRL+ALT+SHIFT+a");
        assert_eq!(portal_trigger("Ctrl+F5"), "CTRL+F5");
        assert_eq!(portal_trigger("Ctrl+Space"), "CTRL+space");
        assert_eq!(portal_trigger("Meta+Esc"), "LOGO+Escape");
        assert_eq!(portal_trigger("Ctrl++"), "CTRL+plus");
        assert_eq!(portal_trigger("Media Play"), "XF86AudioPlay");
        assert_eq!(portal_trigger("Alt+Volume Up"), "ALT+XF86AudioRaiseVolume");
        assert_eq!(portal_trigger("Z"), "z");
    }
}
