// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_discovery.cpp`.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use flutterplay_group_discovery::{
    AdvertiseError, AdvertiserConfig, Availability, BrowserChange, GroupAdvertiser, GroupBrowser,
    GroupRecord, MAX_ENTRY_BYTES, MAX_NAME_BYTES, RECORD_VERSION, TxtMap, from_txt,
    sanitize_group_name, to_txt,
};
use flutterplay_platform::{
    DiscoveredService, DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher,
};

#[derive(Default)]
struct FakePublisherState {
    instance: String,
    port: u16,
    txt: TxtMap,
    active: bool,
    publish_count: usize,
    text_count: usize,
    listener: Option<Arc<dyn Fn(bool) + Send + Sync>>,
}

#[derive(Default)]
struct FakePublisher {
    state: Mutex<FakePublisherState>,
}

impl FakePublisher {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn fail(&self) {
        let listener = {
            let guard = self.state.lock().unwrap();
            guard.listener.clone()
        };
        if let Some(cb) = listener {
            cb(false);
        }
    }

    fn snapshot(&self) -> (String, u16, TxtMap, bool, usize, usize) {
        let guard = self.state.lock().unwrap();
        (
            guard.instance.clone(),
            guard.port,
            guard.txt.clone(),
            guard.active,
            guard.publish_count,
            guard.text_count,
        )
    }
}

impl DiscoveryPublisher for FakePublisher {
    fn publish(&self, instance_name: &str, port: u16, txt: &TxtMap) {
        let mut guard = self.state.lock().unwrap();
        guard.instance = instance_name.to_owned();
        guard.port = port;
        guard.txt = txt.clone();
        guard.active = true;
        guard.publish_count += 1;
    }

    fn set_text(&self, txt: &TxtMap) {
        let mut guard = self.state.lock().unwrap();
        guard.txt = txt.clone();
        guard.text_count += 1;
    }

    fn stop(&self) {
        let mut guard = self.state.lock().unwrap();
        guard.active = false;
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
        let mut guard = self.state.lock().unwrap();
        guard.listener = listener;
    }
}

struct FakeBrowserBackendState {
    available: bool,
    listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>,
}

impl Default for FakeBrowserBackendState {
    fn default() -> Self {
        Self {
            available: true,
            listener: None,
        }
    }
}

#[derive(Default)]
struct FakeBrowserBackend {
    state: Mutex<FakeBrowserBackendState>,
}

impl FakeBrowserBackend {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn set_available(&self, available: bool) {
        self.state.lock().unwrap().available = available;
    }

    fn add(&self, service: DiscoveredService) {
        let listener = self.state.lock().unwrap().listener.clone();
        if let Some(cb) = listener {
            cb(DiscoveryEvent::ServiceResolved(service));
        }
    }

    fn remove(&self, key: &str) {
        let listener = self.state.lock().unwrap().listener.clone();
        if let Some(cb) = listener {
            cb(DiscoveryEvent::ServiceRemoved(key.to_owned()));
        }
    }
}

impl DiscoveryBrowser for FakeBrowserBackend {
    fn start(&self) -> bool {
        self.state.lock().unwrap().available
    }

    fn stop(&self) {}

    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>) {
        self.state.lock().unwrap().listener = listener;
    }
}

fn make_service(key: &str, record: &GroupRecord, port: u16) -> DiscoveredService {
    DiscoveredService {
        key: key.to_owned(),
        host_name: format!("host-{key}.local"),
        addresses: vec![IpAddr::V4(Ipv4Addr::new(192, 0, 2, 20))],
        port,
        txt: to_txt(record).expect("valid TXT map"),
    }
}

fn make_record(id: Vec<u8>) -> GroupRecord {
    GroupRecord {
        name: "Kitchen".to_owned(),
        group_id: id,
        member_count: 2,
        ..GroupRecord::default()
    }
}

fn default_record() -> GroupRecord {
    make_record(vec![b'1'; 16])
}

#[test]
fn sanitize() {
    let cases = [
        ("plain", "Kitchen", "Kitchen"),
        ("trim", "  Kitchen \t", "Kitchen"),
        ("control", "Kit\nchen\x01\x7f", "Kitchen"),
        ("bidi", "Kit\u{202E}chen", "Kitchen"),
        ("line separator", "Kit\u{2028}chen", "Kitchen"),
        ("empty", "", ""),
        ("only control", "\n\t", ""),
        ("unicode", "Küche 🎵", "Küche 🎵"),
        ("long ascii", &"x".repeat(400), &"x".repeat(MAX_NAME_BYTES)),
    ];

    for (label, input, expected) in cases {
        assert_eq!(sanitize_group_name(input), expected, "case {label}");
    }
}

#[test]
fn sanitize_never_cuts_character() {
    let two_byte = "\u{00FC}".repeat(200);
    assert_eq!(sanitize_group_name(&two_byte).len(), MAX_NAME_BYTES);

    let four_byte = "\u{1F3B5}".repeat(100);
    let emoji = sanitize_group_name(&four_byte);
    assert_eq!(emoji.len(), 248);
    assert_eq!(emoji.chars().count(), 62);
}

#[test]
fn txt_round_trip() {
    let mut record = default_record();
    record.locked = true;
    let txt = to_txt(&record).expect("valid TXT");
    assert_eq!(txt.get("v").map(Vec::as_slice), Some(b"3".as_slice()));
    assert_eq!(txt.get("n").map(Vec::as_slice), Some(b"2".as_slice()));
    assert_eq!(txt.get("locked").map(Vec::as_slice), Some(b"1".as_slice()));
    let back = from_txt(&txt).expect("valid decoded record");
    assert_eq!(back.name, record.name);
    assert_eq!(back.group_id, record.group_id);
    assert_eq!(back.member_count, 2);
    assert!(back.locked);
}

#[test]
fn txt_entry_limit() {
    let mut record = default_record();
    record.name = "x".repeat(1000);
    let txt = to_txt(&record).expect("long name truncates cleanly");
    for (key, value) in &txt {
        assert!(key.len() + 1 + value.len() <= MAX_ENTRY_BYTES);
    }

    // A group ID that is too long for one entry makes the record invalid.
    record.group_id = vec![b'h'; 200];
    assert!(to_txt(&record).is_none());
}

#[test]
fn txt_parse_invalid() {
    for key in ["v", "name", "id", "n", "locked"] {
        let mut txt = to_txt(&default_record()).expect("valid TXT");
        txt.remove(key);
        assert!(from_txt(&txt).is_none(), "missing key {key} must fail");
    }
}

#[test]
fn txt_parse_bad_number() {
    let mut txt = to_txt(&default_record()).expect("valid TXT");
    txt.insert("n".to_owned(), b"many".to_vec());
    assert!(from_txt(&txt).is_none());
}

#[test]
fn txt_parse_other_version_needs_only_v() {
    let mut txt = TxtMap::new();
    txt.insert("v".to_owned(), b"7".to_vec());
    let record = from_txt(&txt).expect("other version needs only v");
    assert_eq!(record.version, 7);
}

#[test]
fn advertiser_publishes() {
    let publisher = FakePublisher::new();
    let advertiser = GroupAdvertiser::new(publisher.clone());
    assert!(advertiser.start(
        AdvertiserConfig {
            group_id: vec![0x0a; 16],
            group_name: "Kit\nchen".to_owned(),
        },
        4321,
    ));
    assert!(advertiser.is_active());
    let (instance, port, txt, active, _, _) = publisher.snapshot();
    assert!(active);
    assert_eq!(port, 4321);
    assert_eq!(instance, "flutterplay-0a0a0a0a");
    assert_eq!(
        txt.get("name").map(Vec::as_slice),
        Some(b"Kitchen".as_slice())
    );
    assert_eq!(txt.get("n").map(Vec::as_slice), Some(b"0".as_slice()));
    // Only these keys exist. No key can hold a join key.
    let keys: Vec<&str> = txt.keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["id", "locked", "n", "name", "v"]);
}

#[test]
fn advertiser_updates() {
    let publisher = FakePublisher::new();
    let advertiser = GroupAdvertiser::new(publisher.clone());
    assert!(advertiser.start(
        AdvertiserConfig {
            group_id: vec![0x0a; 16],
            group_name: "Kitchen".to_owned(),
        },
        4321,
    ));
    advertiser.set_member_count(3);
    assert_eq!(
        publisher.snapshot().2.get("n").map(Vec::as_slice),
        Some(b"3".as_slice())
    );
    advertiser.set_group_name("Den\t");
    assert_eq!(
        publisher.snapshot().2.get("name").map(Vec::as_slice),
        Some(b"Den".as_slice())
    );
    advertiser.set_locked(true);
    assert_eq!(
        publisher.snapshot().2.get("locked").map(Vec::as_slice),
        Some(b"1".as_slice())
    );
    let count = publisher.snapshot().5;
    advertiser.set_member_count(3);
    advertiser.set_group_name("Den");
    assert_eq!(publisher.snapshot().5, count);
}

#[test]
fn advertiser_stop() {
    let publisher = FakePublisher::new();
    let advertiser = GroupAdvertiser::new(publisher.clone());
    assert!(advertiser.start(
        AdvertiserConfig {
            group_id: vec![0x0a; 16],
            group_name: "Kitchen".to_owned(),
        },
        4321,
    ));
    advertiser.stop();
    assert!(!advertiser.is_active());
    let (_, _, _, active, _, text_count_before) = publisher.snapshot();
    assert!(!active);
    assert_eq!(text_count_before, 0);
    advertiser.set_member_count(5);
    assert_eq!(publisher.snapshot().5, 0);
}

#[test]
fn advertiser_rejects_long_group_id() {
    let publisher = FakePublisher::new();
    let advertiser = GroupAdvertiser::new(publisher.clone());
    assert!(!advertiser.start(
        AdvertiserConfig {
            group_id: vec![b'h'; 200],
            group_name: "Kitchen".to_owned(),
        },
        4321,
    ));
    assert!(!advertiser.is_active());
    assert_eq!(publisher.snapshot().4, 0);
}

#[test]
fn advertiser_error() {
    let publisher = FakePublisher::new();
    let advertiser = GroupAdvertiser::new(publisher.clone());
    let errors = Arc::new(Mutex::new(Vec::<AdvertiseError>::new()));
    let errors_ref = Arc::clone(&errors);
    advertiser.set_error_listener(Some(Arc::new(move |err| {
        errors_ref.lock().unwrap().push(err);
    })));
    assert!(advertiser.start(
        AdvertiserConfig {
            group_id: vec![0x0a; 16],
            group_name: "Kitchen".to_owned(),
        },
        4321,
    ));
    publisher.fail();
    assert_eq!(*errors.lock().unwrap(), vec![AdvertiseError::PublishFailed]);
    assert!(!advertiser.is_active());
}

#[test]
fn browser_add_change_remove() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    let changes = Arc::new(Mutex::new(Vec::<BrowserChange>::new()));
    let changes_ref = Arc::clone(&changes);
    browser.set_change_listener(Some(Arc::new(move |change| {
        changes_ref.lock().unwrap().push(change);
    })));

    backend.add(make_service("a", &default_record(), 4001));
    assert_eq!(browser.len(), 1);
    assert_eq!(
        changes
            .lock()
            .unwrap()
            .iter()
            .filter(|c| matches!(c, BrowserChange::Inserted { .. }))
            .count(),
        1
    );
    let row = browser.get(0).expect("row 0");
    assert_eq!(row.display_name(), "Kitchen");
    assert_eq!(row.service.host_name, "host-a.local");
    assert_eq!(
        row.service.addresses,
        vec![IpAddr::V4(Ipv4Addr::new(192, 0, 2, 20))]
    );
    assert_eq!(row.service.port, 4001);
    assert_eq!(row.record.member_count, 2);
    assert_eq!(row.record.version, RECORD_VERSION);
    assert!(row.is_joinable());

    let mut more = default_record();
    more.member_count = 5;
    backend.add(make_service("a", &more, 4001));
    assert_eq!(browser.len(), 1);
    assert_eq!(
        changes
            .lock()
            .unwrap()
            .iter()
            .filter(|c| matches!(c, BrowserChange::Updated { .. }))
            .count(),
        1
    );
    assert_eq!(browser.get(0).unwrap().record.member_count, 5);

    // The same data again is not a change.
    backend.add(make_service("a", &more, 4001));
    assert_eq!(
        changes
            .lock()
            .unwrap()
            .iter()
            .filter(|c| matches!(c, BrowserChange::Updated { .. }))
            .count(),
        1
    );

    backend.add(make_service("b", &make_record(vec![b'2'; 16]), 4000));
    assert_eq!(browser.len(), 2);

    backend.remove("a");
    assert_eq!(
        changes
            .lock()
            .unwrap()
            .iter()
            .filter(|c| matches!(c, BrowserChange::Removed { .. }))
            .count(),
        1
    );
    assert_eq!(browser.len(), 1);
    assert_eq!(browser.get(0).unwrap().service.host_name, "host-b.local");

    backend.remove("unknown");
    assert_eq!(browser.len(), 1);
}

#[test]
fn browser_version_mismatch() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    let mut txt = TxtMap::new();
    txt.insert("v".to_owned(), b"2".to_vec());
    txt.insert("name".to_owned(), b"Previous".to_vec());
    let service = DiscoveredService {
        key: "f".to_owned(),
        host_name: "future.local".to_owned(),
        addresses: Vec::new(),
        port: 5000,
        txt,
    };
    backend.add(service);
    assert_eq!(browser.len(), 1);
    let row = browser.get(0).expect("row 0");
    assert_eq!(row.record.version, 2);
    assert!(!row.is_joinable());
    assert_eq!(row.availability(), Availability::VersionMismatch);
}

#[test]
fn browser_locked() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    let mut record = default_record();
    record.locked = true;
    backend.add(make_service("a", &record, 4000));
    assert_eq!(browser.get(0).unwrap().availability(), Availability::Locked);
}

#[test]
fn browser_invalid_record_is_dropped() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    backend.add(make_service("a", &default_record(), 4000));
    assert_eq!(browser.len(), 1);
    let mut broken = make_service("a", &default_record(), 4000);
    broken.txt.remove("v");
    backend.add(broken);
    assert_eq!(browser.len(), 0);
}

#[test]
fn browser_ignores_own_advertisement() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    browser.set_own_group_id(vec![b'1'; 16]);
    backend.add(make_service("own", &make_record(vec![b'1'; 16]), 4000));
    assert_eq!(browser.len(), 0);
    backend.add(make_service("other", &make_record(vec![b'2'; 16]), 4000));
    assert_eq!(browser.len(), 1);

    // The own ID changes. The group with the new own ID leaves the list. The other one comes back.
    browser.set_own_group_id(vec![b'2'; 16]);
    assert_eq!(browser.len(), 1);
    assert_eq!(browser.get(0).unwrap().service.host_name, "host-own.local");
    browser.set_own_group_id(Vec::new());
    assert_eq!(browser.len(), 2);
}

#[test]
fn browser_start_without_daemon() {
    let backend = FakeBrowserBackend::new();
    backend.set_available(false);
    let browser = GroupBrowser::new(backend);
    assert!(!browser.start());
}

#[test]
fn browser_stop_clears_list() {
    let backend = FakeBrowserBackend::new();
    let browser = GroupBrowser::new(backend.clone());
    backend.add(make_service("a", &default_record(), 4000));
    browser.stop();
    assert_eq!(browser.len(), 0);
}
