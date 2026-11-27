// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `SniTray` on a private `dbus-daemon`.
//! A fake `StatusNotifierWatcher` takes the registration of the item.
//! A fake host reads the properties of the item and calls its methods.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Bus, eventually};
use flutterplay_platform::{Tray, TrayEvent, TrayMenuEntry, TrayMenuItem};
use flutterplay_platform_linux::tray::{
    ITEM_PATH, MENU_PATH, SniTray, TrayConfig, WATCHER_SERVICE,
};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedVariant, Proxy, Variant, interface};

const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";
const MENU_INTERFACE: &str = "com.canonical.dbusmenu";

/// The watcher: it records the names of the items.
struct FakeWatcher(Arc<Mutex<Vec<String>>>);

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl FakeWatcher {
    fn register_status_notifier_item(&self, service: &str) {
        self.0.lock().unwrap().push(service.to_owned());
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

struct Setup {
    bus: Bus,
    /// The connection that owns the watcher service when it is there.
    watcher: Connection,
    registered: Arc<Mutex<Vec<String>>>,
    tray: SniTray,
    events: mpsc::UnboundedReceiver<TrayEvent>,
}

const CONFIG_ICON: &str = "local.arae.flutterplay";

fn config() -> TrayConfig {
    TrayConfig {
        app_id: "flutterplay".to_owned(),
        title: "flutterplay".to_owned(),
        icon_name: CONFIG_ICON.to_owned(),
        icon_pixmaps: Vec::new(),
    }
}

/// A bus, a watcher connection (the service is not yet taken), and a tray.
async fn setup(watcher_there: bool) -> Setup {
    let bus = Bus::start();
    let registered = Arc::new(Mutex::new(Vec::new()));
    let watcher = bus.connect().await;
    watcher
        .object_server()
        .at(WATCHER_PATH, FakeWatcher(Arc::clone(&registered)))
        .await
        .unwrap();
    if watcher_there {
        watcher.request_name(WATCHER_SERVICE).await.unwrap();
    }
    let tray = SniTray::start(bus.connect().await, config()).await.unwrap();
    let (sender, events) = mpsc::unbounded_channel();
    tray.set_event_handler(Some(Arc::new(move |event| {
        let _ = sender.send(event);
    })));
    Setup {
        bus,
        watcher,
        registered,
        tray,
        events,
    }
}

async fn next_event(events: &mut mpsc::UnboundedReceiver<TrayEvent>) -> TrayEvent {
    tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("an event in five seconds")
        .expect("the channel is open")
}

/// A host: a connection that reads the item that the watcher got.
struct Host {
    connection: Connection,
    service: String,
}

impl Host {
    async fn new(setup: &Setup) -> Self {
        let service = eventually(|| setup.registered.lock().unwrap().first().cloned()).await;
        Self {
            connection: setup.bus.connect().await,
            service,
        }
    }

    async fn proxy(&self, path: &'static str, interface: &'static str) -> Proxy<'static> {
        zbus::proxy::Builder::new(&self.connection)
            .destination(self.service.clone())
            .path(path)
            .interface(interface)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .unwrap()
    }

    async fn item(&self) -> Proxy<'static> {
        self.proxy(ITEM_PATH, ITEM_INTERFACE).await
    }

    async fn menu(&self) -> Proxy<'static> {
        self.proxy(MENU_PATH, MENU_INTERFACE).await
    }
}

fn item(id: &str, label: &str, icon: &str, enabled: bool) -> TrayMenuEntry {
    TrayMenuEntry::Item(TrayMenuItem {
        id: id.to_owned(),
        label: label.to_owned(),
        icon: icon.to_owned(),
        enabled,
    })
}

/// The menu of `TrayIcon` in C++: the order and the icon names.
fn menu_entries() -> Vec<TrayMenuEntry> {
    vec![
        item("playPause", "Play", "media-playback-start", false),
        item("next", "Next", "media-skip-forward", true),
        item("previous", "Previous", "media-skip-backward", true),
        TrayMenuEntry::Separator,
        item("toggleWindow", "Show flutterplay", "window", true),
        item("miniPlayer", "Mini player", "view-restore", true),
        item("settings", "Settings", "configure", true),
        item("quit", "Quit", "application-exit", true),
    ]
}

type Layout = (u32, (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>));

/// The identifier and the properties of each child of the root in a layout.
fn children(layout: &Layout) -> Vec<(i32, HashMap<String, OwnedVariant>)> {
    layout
        .1
        .2
        .iter()
        .map(|child| {
            let structure = zbus::Structure::try_from(child.try_clone().unwrap()).unwrap();
            let fields = structure.fields();
            let id = i32::try_from(fields[0].try_clone().unwrap()).unwrap();
            let properties = HashMap::<String, OwnedVariant>::try_from(
                zbus::Dict::try_from(fields[1].try_clone().unwrap()).unwrap(),
            )
            .unwrap();
            (id, properties)
        })
        .collect()
}

fn text(properties: &HashMap<String, OwnedVariant>, name: &str) -> String {
    String::try_from(properties[name].try_clone().unwrap()).unwrap()
}

fn flag(properties: &HashMap<String, OwnedVariant>, name: &str) -> bool {
    bool::try_from(properties[name].try_clone().unwrap()).unwrap()
}

// C++ case `theWatcherServiceDecidesTheAvailability` (tst_trayicon).
#[tokio::test(flavor = "multi_thread")]
async fn the_watcher_service_decides_the_availability() {
    let mut setup = setup(false).await;
    assert!(!setup.tray.is_available());

    setup.watcher.request_name(WATCHER_SERVICE).await.unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::AvailableChanged(true)
    );
    assert!(setup.tray.is_available());

    setup.watcher.release_name(WATCHER_SERVICE).await.unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::AvailableChanged(false)
    );
    assert!(!setup.tray.is_available());

    // An item that starts while the watcher is there is available at once.
    setup.watcher.request_name(WATCHER_SERVICE).await.unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::AvailableChanged(true)
    );
    let later = SniTray::start(setup.bus.connect().await, config())
        .await
        .unwrap();
    assert!(later.is_available());
    // The first item had no event for the start, and no event came twice.
    assert!(setup.events.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_item_registers_with_the_watcher_each_time_it_appears() {
    let setup = setup(true).await;
    let first = eventually(|| setup.registered.lock().unwrap().first().cloned()).await;
    assert!(first.starts_with(&format!(
        "org.kde.StatusNotifierItem-{}-",
        std::process::id()
    )));

    setup.watcher.release_name(WATCHER_SERVICE).await.unwrap();
    eventually(|| (!setup.tray.is_available()).then_some(())).await;
    setup.watcher.request_name(WATCHER_SERVICE).await.unwrap();
    eventually(|| (setup.registered.lock().unwrap().len() == 2).then_some(())).await;
    assert_eq!(setup.registered.lock().unwrap()[1], first);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_item_is_an_active_application_status_item_with_an_icon_name() {
    let setup = setup(true).await;
    let item = Host::new(&setup).await.item().await;
    assert_eq!(
        item.get_property::<String>("Category").await.unwrap(),
        "ApplicationStatus"
    );
    assert_eq!(
        item.get_property::<String>("Id").await.unwrap(),
        "flutterplay"
    );
    assert_eq!(
        item.get_property::<String>("Title").await.unwrap(),
        "flutterplay"
    );
    assert_eq!(
        item.get_property::<String>("Status").await.unwrap(),
        "Active"
    );
    assert_eq!(
        item.get_property::<String>("IconName").await.unwrap(),
        CONFIG_ICON
    );
    assert_eq!(item.get_property::<u32>("WindowId").await.unwrap(), 0);
    assert!(!item.get_property::<bool>("ItemIsMenu").await.unwrap());
    assert!(
        item.get_property::<Vec<(i32, i32, Vec<u8>)>>("IconPixmap")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        item.get_property::<zbus::OwnedObjectPath>("Menu")
            .await
            .unwrap()
            .as_str(),
        MENU_PATH
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tool_tip_has_the_icon_the_title_and_the_subtitle() {
    let setup = setup(true).await;
    let item = Host::new(&setup).await.item().await;
    type ToolTip = (String, Vec<(i32, i32, Vec<u8>)>, String, String);
    assert_eq!(
        item.get_property::<ToolTip>("ToolTip").await.unwrap(),
        (
            CONFIG_ICON.to_owned(),
            Vec::new(),
            String::new(),
            String::new()
        )
    );

    let mut changes = item.receive_signal("NewToolTip").await.unwrap();
    setup.tray.set_tooltip("Song", "Artist \u{b7} Playing");
    tokio::time::timeout(Duration::from_secs(5), changes.next())
        .await
        .expect("the signal NewToolTip")
        .unwrap();
    assert_eq!(
        item.get_property::<ToolTip>("ToolTip").await.unwrap(),
        (
            CONFIG_ICON.to_owned(),
            Vec::new(),
            "Song".to_owned(),
            "Artist \u{b7} Playing".to_owned()
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_click_a_middle_click_and_a_vertical_scroll_send_events() {
    let mut setup = setup(true).await;
    let item = Host::new(&setup).await.item().await;

    item.call::<_, _, ()>("Activate", &(10i32, 20i32))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::ActivateRequested
    );
    item.call::<_, _, ()>("SecondaryActivate", &(10i32, 20i32))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::SecondaryActivateRequested
    );
    item.call::<_, _, ()>("Scroll", &(120i32, "vertical"))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::ScrollRequested(120)
    );
    item.call::<_, _, ()>("Scroll", &(-120i32, "Vertical"))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::ScrollRequested(-120)
    );
    // A horizontal scroll sends nothing. The next event is the one after it.
    item.call::<_, _, ()>("Scroll", &(120i32, "horizontal"))
        .await
        .unwrap();
    item.call::<_, _, ()>("Activate", &(0i32, 0i32))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::ActivateRequested
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_menu_has_the_entries_in_order_with_text_icon_and_state() {
    let setup = setup(true).await;
    let menu = Host::new(&setup).await.menu().await;
    assert_eq!(menu.get_property::<u32>("Version").await.unwrap(), 3);

    let empty: Layout = menu
        .call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
        .await
        .unwrap();
    assert!(children(&empty).is_empty());

    let mut updates = menu.receive_signal("LayoutUpdated").await.unwrap();
    setup.tray.set_menu(menu_entries());
    tokio::time::timeout(Duration::from_secs(5), updates.next())
        .await
        .expect("the signal LayoutUpdated")
        .unwrap();

    let layout: Layout = menu
        .call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
        .await
        .unwrap();
    assert_eq!(layout.0, 1);
    assert_eq!(layout.1.0, 0);
    let rows = children(&layout);
    let labels: Vec<_> = rows
        .iter()
        .map(|(_, p)| p.get("label").map(|_| text(p, "label")).unwrap_or_default())
        .collect();
    assert_eq!(
        labels,
        [
            "Play",
            "Next",
            "Previous",
            "",
            "Show flutterplay",
            "Mini player",
            "Settings",
            "Quit"
        ]
    );
    assert_eq!(text(&rows[3].1, "type"), "separator");
    assert_eq!(rows[0].0, 1);
    assert_eq!(text(&rows[0].1, "icon-name"), "media-playback-start");
    assert!(!flag(&rows[0].1, "enabled"));
    assert!(flag(&rows[1].1, "enabled"));
    assert_eq!(text(&rows[7].1, "icon-name"), "application-exit");

    // The same menu again changes nothing. A new text gives a new revision.
    setup.tray.set_menu(menu_entries());
    let mut changed = menu_entries();
    changed[0] = item("playPause", "Pause", "media-playback-pause", true);
    setup.tray.set_menu(changed);
    tokio::time::timeout(Duration::from_secs(5), updates.next())
        .await
        .unwrap()
        .unwrap();
    let layout: Layout = menu
        .call("GetLayout", &(0i32, -1i32, Vec::<String>::new()))
        .await
        .unwrap();
    assert_eq!(layout.0, 2);
    assert_eq!(text(&children(&layout)[0].1, "label"), "Pause");

    let group: Vec<(i32, HashMap<String, OwnedVariant>)> = menu
        .call("GetGroupProperties", &(vec![2i32], Vec::<String>::new()))
        .await
        .unwrap();
    assert_eq!(group.len(), 1);
    assert_eq!(text(&group[0].1, "label"), "Next");
    let label: OwnedVariant = menu.call("GetProperty", &(5i32, "label")).await.unwrap();
    assert_eq!(String::try_from(label).unwrap(), "Show flutterplay");
    assert!(
        !menu
            .call::<_, _, bool>("AboutToShow", &(0i32,))
            .await
            .unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_click_on_an_enabled_menu_item_sends_its_identifier() {
    let mut setup = setup(true).await;
    let menu = Host::new(&setup).await.menu().await;
    setup.tray.set_menu(menu_entries());
    let mut updates = menu.receive_signal("LayoutUpdated").await.unwrap();
    let _ = tokio::time::timeout(Duration::from_millis(500), updates.next()).await;

    let data = Variant::from(0i32);
    // Item 2 is "next", item 1 is "playPause" (off), item 4 is the separator.
    menu.call::<_, _, ()>("Event", &(2i32, "clicked", &data, 0u32))
        .await
        .unwrap();
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::MenuTriggered("next".to_owned())
    );
    menu.call::<_, _, ()>("Event", &(1i32, "clicked", &data, 0u32))
        .await
        .unwrap();
    menu.call::<_, _, ()>("Event", &(4i32, "clicked", &data, 0u32))
        .await
        .unwrap();
    menu.call::<_, _, ()>("Event", &(99i32, "clicked", &data, 0u32))
        .await
        .unwrap();
    menu.call::<_, _, ()>("Event", &(3i32, "hovered", &data, 0u32))
        .await
        .unwrap();
    let unknown: Vec<i32> = menu
        .call(
            "EventGroup",
            &(vec![
                (8i32, "clicked", &data, 0u32),
                (99i32, "clicked", &data, 0u32),
            ],),
        )
        .await
        .unwrap();
    assert_eq!(unknown, vec![99]);
    assert_eq!(
        next_event(&mut setup.events).await,
        TrayEvent::MenuTriggered("quit".to_owned())
    );
    assert!(setup.events.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_icon_of_pixmaps_has_no_name_and_the_tool_tip_has_the_same_pixmaps() {
    type Pixmaps = Vec<(i32, i32, Vec<u8>)>;
    type ToolTip = (String, Pixmaps, String, String);
    let pixmaps: Pixmaps = vec![(1, 2, vec![255, 1, 2, 3, 255, 4, 5, 6])];
    let bus = Bus::start();
    let registered = Arc::new(Mutex::new(Vec::new()));
    let watcher = bus.connect().await;
    watcher
        .object_server()
        .at(WATCHER_PATH, FakeWatcher(Arc::clone(&registered)))
        .await
        .unwrap();
    watcher.request_name(WATCHER_SERVICE).await.unwrap();
    let config = TrayConfig {
        icon_name: String::new(),
        icon_pixmaps: pixmaps.clone(),
        ..config()
    };
    let tray = SniTray::start(bus.connect().await, config).await.unwrap();
    let service = eventually(|| registered.lock().unwrap().first().cloned()).await;
    let host = bus.connect().await;
    let item: Proxy<'_> = zbus::proxy::Builder::new(&host)
        .destination(service)
        .path(ITEM_PATH)
        .interface(ITEM_INTERFACE)
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .unwrap();
    assert_eq!(item.get_property::<String>("IconName").await.unwrap(), "");
    assert_eq!(
        item.get_property::<Pixmaps>("IconPixmap").await.unwrap(),
        pixmaps
    );
    let tip = item.get_property::<ToolTip>("ToolTip").await.unwrap();
    assert_eq!((tip.0.as_str(), tip.1), ("", pixmaps));
    drop(tray);
    drop(watcher);
}
