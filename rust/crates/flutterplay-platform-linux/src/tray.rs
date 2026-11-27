// SPDX-License-Identifier: GPL-3.0-or-later
//! The system tray icon as a StatusNotifierItem (`org.kde.StatusNotifierItem`) with a
//! `com.canonical.dbusmenu` menu, on zbus.
//!
//! The behavior is the behavior of `KdeTrayItem` and `TrayIcon` in the C++ application:
//!
//! * The item has the category `ApplicationStatus` and the status `Active` for the whole run.
//!   So the tray never hides it. The icon is a name of the icon theme or, when the config has pixmaps, the pixmaps.
//!   A host looks up a name in its own icon theme. It does not find the icon of an application that is not installed
//!   in the system (an AppImage). So the caller gives pixmaps and an empty name for such an icon.
//! * The tray is available when the bus has the service `org.kde.StatusNotifierWatcher`.
//!   The item follows the service. It registers again when the service comes back.
//! * A click sends `ActivateRequested`. A middle click sends `SecondaryActivateRequested`.
//!   A vertical scroll sends `ScrollRequested`. A horizontal scroll sends nothing.
//! * The tool tip has the icon (name and pixmaps of the config), the title, and the subtitle.
//!
//! The crate takes the connection from the caller. So the caller decides the bus.
//! The text of the menu and the tool tip comes from the caller.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use flutterplay_platform::{Tray, TrayEvent, TrayMenuEntry};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Structure, Variant, interface};

/// The service of the watcher that a system tray provides.
pub const WATCHER_SERVICE: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const WATCHER_INTERFACE: &str = "org.kde.StatusNotifierWatcher";
/// The object path of the item (the path that KDE and the other hosts expect).
pub const ITEM_PATH: &str = "/StatusNotifierItem";
const ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";
/// The object path of the menu.
pub const MENU_PATH: &str = "/MenuBar";
const MENU_INTERFACE: &str = "com.canonical.dbusmenu";

/// The time that a call to the watcher can take.
const REGISTER_TIMEOUT: Duration = Duration::from_secs(5);

/// Number that makes the service name of each item in one process different.
static ITEM_COUNTER: AtomicU32 = AtomicU32::new(1);

/// The settings of the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayConfig {
    /// The identifier of the application (the `Id` property), for example `flutterplay`.
    pub app_id: String,
    /// The name that the tray shows when the tool tip is empty (the `Title` property).
    pub title: String,
    /// The name of the icon of the icon theme. An empty name means that the icon is in `icon_pixmaps`.
    pub icon_name: String,
    /// The icon as pixmaps: the width, the height, and the bytes in the order alpha, red, green, blue (the format of the
    /// specification). The list can have more than one size.
    pub icon_pixmaps: Vec<(i32, i32, Vec<u8>)>,
}

/// The state that the D-Bus objects and the owner share.
#[derive(Default)]
struct Shared {
    available: bool,
    tooltip: (String, String),
    entries: Vec<TrayMenuEntry>,
    revision: u32,
    handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>,
}

type SharedState = Arc<Mutex<Shared>>;

fn lock(shared: &SharedState) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Send an event to the handler. The call runs outside the lock.
fn emit(shared: &SharedState, event: TrayEvent) {
    let handler = lock(shared).handler.clone();
    if let Some(handler) = handler {
        handler(event);
    }
}

/// The value of the property `ToolTip`: the icon name, the icon pixmaps, the title, and the text.
type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);

/// The D-Bus object `org.kde.StatusNotifierItem`.
struct Item {
    config: TrayConfig,
    shared: SharedState,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, _x: i32, _y: i32) {
        emit(&self.shared, TrayEvent::ActivateRequested);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {
        emit(&self.shared, TrayEvent::SecondaryActivateRequested);
    }

    fn scroll(&self, delta: i32, orientation: &str) {
        if orientation.eq_ignore_ascii_case("vertical") {
            emit(&self.shared, TrayEvent::ScrollRequested(delta));
        }
    }

    /// The host shows the menu from the `Menu` property. The call has nothing to do.
    fn context_menu(&self, _x: i32, _y: i32) {}

    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> String {
        self.config.app_id.clone()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.config.title.clone()
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        self.config.icon_name.clone()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        self.config.icon_pixmaps.clone()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        let (title, subtitle) = lock(&self.shared).tooltip.clone();
        (
            self.config.icon_name.clone(),
            self.config.icon_pixmaps.clone(),
            title,
            subtitle,
        )
    }

    /// False: a click activates the item, and the menu comes from a click with the right button.
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).expect("the menu path is valid")
    }
}

/// The identifier of an entry in the menu: the entries count from 1, and the root is 0.
fn entry_id(index: usize) -> i32 {
    i32::try_from(index + 1).unwrap_or(i32::MAX)
}

fn entry_at(entries: &[TrayMenuEntry], id: i32) -> Option<&TrayMenuEntry> {
    usize::try_from(id.checked_sub(1)?)
        .ok()
        .and_then(|index| entries.get(index))
}

fn owned(value: impl Into<Variant<'static>>) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).expect("a plain value has no file descriptor")
}

/// The properties of one entry in the format of dbusmenu.
fn entry_properties(entry: &TrayMenuEntry) -> HashMap<String, OwnedVariant> {
    let mut properties = HashMap::new();
    match entry {
        TrayMenuEntry::Separator => {
            properties.insert("type".to_owned(), owned("separator"));
        }
        TrayMenuEntry::Item(item) => {
            properties.insert("label".to_owned(), owned(item.label.clone()));
            properties.insert("enabled".to_owned(), owned(item.enabled));
            if !item.icon.is_empty() {
                properties.insert("icon-name".to_owned(), owned(item.icon.clone()));
            }
        }
    }
    properties
}

type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

fn root_properties() -> HashMap<String, OwnedVariant> {
    HashMap::from([("children-display".to_owned(), owned("submenu"))])
}

/// The layout node of an entry: `(id, properties, children)` with no children.
fn entry_node(id: i32, entry: &TrayMenuEntry) -> Layout {
    (id, entry_properties(entry), Vec::new())
}

/// A child node as a variant, the format of the array `av` in `GetLayout`.
fn child_variant(node: Layout) -> OwnedVariant {
    let (id, properties, children) = node;
    let properties: HashMap<String, Variant<'static>> = properties
        .into_iter()
        .map(|(name, value)| (name, Variant::from(value)))
        .collect();
    let children: Vec<Variant<'static>> = children.into_iter().map(Variant::from).collect();
    let structure = Structure::builder()
        .add_field(id)
        .add_field(properties)
        .add_field(children)
        .build()
        .expect("the structure has three fields");
    owned(Variant::Structure(structure))
}

/// The D-Bus object `com.canonical.dbusmenu`.
struct Menu {
    shared: SharedState,
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    /// Return the layout below `parent_id`. The menu has one level, so a depth of 0 gives the
    /// parent without children.
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, Layout)> {
        let shared = lock(&self.shared);
        let node = if parent_id == 0 {
            let children = if recursion_depth == 0 {
                Vec::new()
            } else {
                shared
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| child_variant(entry_node(entry_id(index), entry)))
                    .collect()
            };
            (0, root_properties(), children)
        } else {
            let entry = entry_at(&shared.entries, parent_id)
                .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no item {parent_id}")))?;
            entry_node(parent_id, entry)
        };
        Ok((shared.revision, node))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedVariant>)> {
        let shared = lock(&self.shared);
        let all: Vec<i32> = (0..shared.entries.len()).map(entry_id).collect();
        let wanted = if ids.is_empty() { all } else { ids };
        wanted
            .into_iter()
            .filter_map(|id| {
                if id == 0 {
                    Some((0, root_properties()))
                } else {
                    entry_at(&shared.entries, id).map(|entry| (id, entry_properties(entry)))
                }
            })
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<OwnedVariant> {
        let shared = lock(&self.shared);
        let properties = if id == 0 {
            root_properties()
        } else {
            entry_properties(
                entry_at(&shared.entries, id)
                    .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no item {id}")))?,
            )
        };
        properties
            .into_iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no property {name}")))
    }

    /// A click on an enabled item sends `MenuTriggered`. The other events do nothing.
    fn event(&self, id: i32, event_id: &str, _data: OwnedVariant, _timestamp: u32) {
        if event_id != "clicked" {
            return;
        }
        let triggered = match entry_at(&lock(&self.shared).entries, id) {
            Some(TrayMenuEntry::Item(item)) if item.enabled => Some(item.id.clone()),
            _ => None,
        };
        if let Some(item_id) = triggered {
            emit(&self.shared, TrayEvent::MenuTriggered(item_id));
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        let mut unknown = Vec::new();
        for (id, event_id, data, timestamp) in events {
            if id != 0 && entry_at(&lock(&self.shared).entries, id).is_none() {
                unknown.push(id);
            } else {
                self.event(id, &event_id, data, timestamp);
            }
        }
        unknown
    }

    /// The menu is always current, so no layout update is needed before it opens.
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The system tray icon of the application.
///
/// Create it with `SniTray::start`. The icon goes away when the value drops and the connection
/// closes.
pub struct SniTray {
    shared: SharedState,
    signals: mpsc::UnboundedSender<Signal>,
    tasks: Vec<JoinHandle<()>>,
}

/// A signal that the owner asks for. One task sends them, so they keep their order.
enum Signal {
    ToolTip,
    Layout(u32),
}

impl SniTray {
    /// Put the item and its menu on `connection`. Ask for the service name of the item, and watch the watcher service.
    /// Call it inside a tokio runtime.
    /// Use a multi-thread runtime, or keep the runtime busy, because the D-Bus calls of the item run on it.
    pub async fn start(connection: Connection, config: TrayConfig) -> zbus::Result<Self> {
        let shared = SharedState::default();
        let service = format!(
            "org.kde.StatusNotifierItem-{}-{}",
            std::process::id(),
            ITEM_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let server = connection.object_server();
        server
            .at(
                ITEM_PATH,
                Item {
                    config,
                    shared: Arc::clone(&shared),
                },
            )
            .await?;
        server
            .at(
                MENU_PATH,
                Menu {
                    shared: Arc::clone(&shared),
                },
            )
            .await?;
        connection.request_name(service.as_str()).await?;

        // Subscribe before the first check, so that no change of the owner gets lost.
        let dbus = DBusProxy::new(&connection).await?;
        let mut owner_changes = dbus
            .receive_name_owner_changed_with_args(&[(0, WATCHER_SERVICE)])
            .await?;
        let present = dbus
            .name_has_owner(BusName::try_from(WATCHER_SERVICE)?)
            .await?;
        lock(&shared).available = present;
        if present {
            register_item(&connection, &service).await;
        }

        let task = {
            let connection = connection.clone();
            let shared = Arc::clone(&shared);
            tokio::spawn(async move {
                while let Some(change) = owner_changes.next().await {
                    let Ok(args) = change.args() else { continue };
                    let present = args.new_owner().is_some();
                    let changed = {
                        let mut state = lock(&shared);
                        std::mem::replace(&mut state.available, present) != present
                    };
                    if present {
                        register_item(&connection, &service).await;
                    }
                    if changed {
                        emit(&shared, TrayEvent::AvailableChanged(present));
                    }
                }
            })
        };
        let (signals, mut requests) = mpsc::unbounded_channel();
        let sender = {
            let connection = connection.clone();
            tokio::spawn(async move {
                // A failure means that the connection is gone, so the task ignores it.
                while let Some(signal) = requests.recv().await {
                    let _ = match signal {
                        Signal::ToolTip => {
                            connection
                                .emit_signal(
                                    None::<&str>,
                                    ITEM_PATH,
                                    ITEM_INTERFACE,
                                    "NewToolTip",
                                    &(),
                                )
                                .await
                        }
                        Signal::Layout(revision) => {
                            connection
                                .emit_signal(
                                    None::<&str>,
                                    MENU_PATH,
                                    MENU_INTERFACE,
                                    "LayoutUpdated",
                                    &(revision, 0i32),
                                )
                                .await
                        }
                    };
                }
            })
        };
        Ok(Self {
            shared,
            signals,
            tasks: vec![task, sender],
        })
    }
}

/// Tell the watcher about the item. A failure means the watcher is gone. The next appearance of
/// the watcher starts the call again.
async fn register_item(connection: &Connection, service: &str) {
    let body = (service,);
    let call = connection.call_method(
        Some(WATCHER_SERVICE),
        ObjectPath::from_static_str_unchecked(WATCHER_PATH),
        Some(WATCHER_INTERFACE),
        "RegisterStatusNotifierItem",
        &body,
    );
    // A watcher that does not answer shall not block the start.
    let _ = tokio::time::timeout(REGISTER_TIMEOUT, call).await;
}

impl Drop for SniTray {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

impl Tray for SniTray {
    fn is_available(&self) -> bool {
        lock(&self.shared).available
    }

    fn set_tooltip(&self, title: &str, subtitle: &str) {
        let tooltip = (title.to_owned(), subtitle.to_owned());
        {
            let mut state = lock(&self.shared);
            if state.tooltip == tooltip {
                return;
            }
            state.tooltip = tooltip;
        }
        let _ = self.signals.send(Signal::ToolTip);
    }

    fn set_menu(&self, entries: Vec<TrayMenuEntry>) {
        let revision = {
            let mut state = lock(&self.shared);
            if state.entries == entries {
                return;
            }
            state.entries = entries;
            state.revision += 1;
            state.revision
        };
        let _ = self.signals.send(Signal::Layout(revision));
    }

    fn set_event_handler(&self, handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>) {
        lock(&self.shared).handler = handler;
    }
}
