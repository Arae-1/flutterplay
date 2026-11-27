// SPDX-License-Identifier: GPL-3.0-or-later
//! Test of `SecretServiceStore` against a mock Secret Service on a private `dbus-daemon`.
//!
//! The mock holds the items in memory.
//! Each test starts its own bus. So the test never touches the session bus of the user.
//! The values in the tests are fake.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_platform::SecretStore;
use flutterplay_platform_linux::SecretServiceStore;
use zbus::{ObjectServer, OwnedObjectPath, OwnedVariant, Variant, interface};

const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const COLLECTION_PATH: &str = "/org/freedesktop/secrets/collection/mock";
const LABEL_PROPERTY: &str = "org.freedesktop.Secret.Item.Label";
const ATTRIBUTES_PROPERTY: &str = "org.freedesktop.Secret.Item.Attributes";

/// One item of the mock.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    label: String,
    attributes: BTreeMap<String, String>,
    value: Vec<u8>,
    content_type: String,
}

#[derive(Default)]
struct State {
    items: BTreeMap<u32, Record>,
    next_id: u32,
}

type Shared = Arc<Mutex<State>>;

fn item_path(id: u32) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("{COLLECTION_PATH}/{id}")).unwrap()
}

fn matches(record: &Record, query: &HashMap<String, String>) -> bool {
    query
        .iter()
        .all(|(name, value)| record.attributes.get(name) == Some(value))
}

fn search(state: &Shared, query: &HashMap<String, String>) -> Vec<OwnedObjectPath> {
    let state = state.lock().unwrap();
    state
        .items
        .iter()
        .filter(|(_, record)| matches(record, query))
        .map(|(id, _)| item_path(*id))
        .collect()
}

fn secret_of(record: &Record) -> (OwnedObjectPath, Vec<u8>, Vec<u8>, String) {
    (
        OwnedObjectPath::try_from("/org/freedesktop/secrets/session/mock").unwrap(),
        Vec::new(),
        record.value.clone(),
        record.content_type.clone(),
    )
}

struct MockService(Shared);

#[interface(name = "org.freedesktop.Secret.Service")]
impl MockService {
    fn open_session(
        &self,
        algorithm: &str,
        _input: OwnedVariant,
    ) -> zbus::fdo::Result<(OwnedVariant, OwnedObjectPath)> {
        if algorithm != "plain" {
            return Err(zbus::fdo::Error::NotSupported(
                "only the plain algorithm".to_owned(),
            ));
        }
        Ok((
            OwnedVariant::try_from(Variant::from("")).unwrap(),
            OwnedObjectPath::try_from("/org/freedesktop/secrets/session/mock").unwrap(),
        ))
    }

    fn read_alias(&self, name: &str) -> OwnedObjectPath {
        if name == "default" {
            OwnedObjectPath::try_from(COLLECTION_PATH).unwrap()
        } else {
            OwnedObjectPath::try_from("/").unwrap()
        }
    }

    #[zbus(property)]
    fn collections(&self) -> Vec<OwnedObjectPath> {
        vec![OwnedObjectPath::try_from(COLLECTION_PATH).unwrap()]
    }

    fn search_items(
        &self,
        attributes: HashMap<String, String>,
    ) -> (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) {
        (search(&self.0, &attributes), Vec::new())
    }
}

struct MockCollection(Shared);

#[interface(name = "org.freedesktop.Secret.Collection")]
impl MockCollection {
    fn search_items(&self, attributes: HashMap<String, String>) -> Vec<OwnedObjectPath> {
        search(&self.0, &attributes)
    }

    async fn create_item(
        &self,
        properties: HashMap<String, OwnedVariant>,
        secret: (OwnedObjectPath, Vec<u8>, Vec<u8>, String),
        replace: bool,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let bad = |what: &str| zbus::fdo::Error::InvalidArgs(what.to_owned());
        let label = String::try_from(
            properties
                .get(LABEL_PROPERTY)
                .ok_or_else(|| bad("label"))?
                .clone(),
        )
        .map_err(|_| bad("label type"))?;
        let attributes = HashMap::<String, String>::try_from(
            properties
                .get(ATTRIBUTES_PROPERTY)
                .ok_or_else(|| bad("attributes"))?
                .clone(),
        )
        .map_err(|_| bad("attributes type"))?;
        let record = Record {
            label,
            attributes: attributes.into_iter().collect(),
            value: secret.2,
            content_type: secret.3,
        };
        let (id, created) = {
            let mut state = self.0.lock().unwrap();
            let existing = replace
                .then(|| {
                    state
                        .items
                        .iter()
                        .find(|(_, other)| other.attributes == record.attributes)
                        .map(|(id, _)| *id)
                })
                .flatten();
            match existing {
                Some(id) => {
                    state.items.insert(id, record);
                    (id, false)
                }
                None => {
                    state.next_id += 1;
                    let id = state.next_id;
                    state.items.insert(id, record);
                    (id, true)
                }
            }
        };
        if created {
            server
                .at(item_path(id), MockItem(Arc::clone(&self.0), id))
                .await?;
        }
        Ok((item_path(id), OwnedObjectPath::try_from("/").unwrap()))
    }

    #[zbus(property)]
    fn locked(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn label(&self) -> String {
        "mock".to_owned()
    }

    #[zbus(property)]
    fn items(&self) -> Vec<OwnedObjectPath> {
        search(&self.0, &HashMap::new())
    }
}

struct MockItem(Shared, u32);

impl MockItem {
    fn record(&self) -> zbus::fdo::Result<Record> {
        self.0
            .lock()
            .unwrap()
            .items
            .get(&self.1)
            .cloned()
            .ok_or_else(|| zbus::fdo::Error::UnknownObject("deleted".to_owned()))
    }
}

#[interface(name = "org.freedesktop.Secret.Item")]
impl MockItem {
    fn get_secret(
        &self,
        _session: OwnedObjectPath,
    ) -> zbus::fdo::Result<(OwnedObjectPath, Vec<u8>, Vec<u8>, String)> {
        Ok(secret_of(&self.record()?))
    }

    async fn delete(
        &self,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        self.0.lock().unwrap().items.remove(&self.1);
        server.remove::<MockItem, _>(item_path(self.1)).await?;
        Ok(OwnedObjectPath::try_from("/").unwrap())
    }

    #[zbus(property)]
    fn locked(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn label(&self) -> zbus::fdo::Result<String> {
        Ok(self.record()?.label)
    }

    #[zbus(property)]
    fn attributes(&self) -> zbus::fdo::Result<HashMap<String, String>> {
        Ok(self.record()?.attributes.into_iter().collect())
    }
}

/// A `dbus-daemon` process. It stops when the value drops.
struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A private bus with the mock on it.
struct Fixture {
    _daemon: Daemon,
    _dir: tempfile::TempDir,
    _mock: zbus::Connection,
    client: zbus::Connection,
    state: Shared,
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

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, address) = start_daemon(dir.path());
    let state = Shared::default();
    let mock = zbus::connection::Builder::address(address.as_str())
        .name("org.freedesktop.secrets")
        .serve_at(SERVICE_PATH, MockService(Arc::clone(&state)))
        .serve_at(COLLECTION_PATH, MockCollection(Arc::clone(&state)))
        .build()
        .await
        .unwrap();
    let client = zbus::connection::Builder::address(address.as_str())
        .build()
        .await
        .unwrap();
    Fixture {
        _daemon: daemon,
        _dir: dir,
        _mock: mock,
        client,
        state,
    }
}

fn plain_item(label: &str, user: &str, value: &[u8], kind: &str) -> Record {
    let mut attributes = BTreeMap::from([
        ("user".to_owned(), user.to_owned()),
        ("server".to_owned(), "testapp".to_owned()),
        ("type".to_owned(), kind.to_owned()),
    ]);
    if kind == "plaintext" {
        attributes.insert("xdg:schema".to_owned(), "org.qt.keychain".to_owned());
    }
    Record {
        label: label.to_owned(),
        attributes,
        value: value.to_vec(),
        content_type: "text/plain; charset=utf8".to_owned(),
    }
}

fn seed(fixture: &Fixture, record: Record) {
    let mut state = fixture.state.lock().unwrap();
    state.next_id += 1;
    let id = state.next_id;
    state.items.insert(id, record);
}

async fn register_seeded_items(fixture: &Fixture) {
    let ids: Vec<u32> = fixture
        .state
        .lock()
        .unwrap()
        .items
        .keys()
        .copied()
        .collect();
    for id in ids {
        fixture
            ._mock
            .object_server()
            .at(item_path(id), MockItem(Arc::clone(&fixture.state), id))
            .await
            .unwrap();
    }
}

fn store(fixture: &Fixture) -> SecretServiceStore {
    SecretServiceStore::with_connection("testapp", fixture.client.clone())
}

fn records(fixture: &Fixture) -> Vec<Record> {
    fixture
        .state
        .lock()
        .unwrap()
        .items
        .values()
        .cloned()
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn get_of_a_missing_key_is_none() {
    let fixture = fixture().await;
    assert_eq!(store(&fixture).get("profile-1").await, Ok(None));
}

#[tokio::test(flavor = "multi_thread")]
async fn put_writes_the_item_that_qtkeychain_writes() {
    let fixture = fixture().await;
    store(&fixture)
        .put("profile-1", "fake pässword")
        .await
        .unwrap();
    let items = records(&fixture);
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(
        item.attributes,
        BTreeMap::from([
            ("server".to_owned(), "testapp".to_owned()),
            ("type".to_owned(), "plaintext".to_owned()),
            ("user".to_owned(), "profile-1".to_owned()),
            ("xdg:schema".to_owned(), "org.qt.keychain".to_owned()),
        ])
    );
    assert_eq!(item.label, "testapp/profile-1");
    assert_eq!(item.value, "fake pässword".as_bytes());
    assert_eq!(item.content_type, "text/plain");
}

#[tokio::test(flavor = "multi_thread")]
async fn put_then_get_then_delete() {
    let fixture = fixture().await;
    let store = store(&fixture);
    store.put("profile-1", "one").await.unwrap();
    store.put("profile-2", "two").await.unwrap();
    assert_eq!(store.get("profile-1").await, Ok(Some("one".to_owned())));
    assert_eq!(store.get("profile-2").await, Ok(Some("two".to_owned())));
    store.delete("profile-1").await.unwrap();
    assert_eq!(store.get("profile-1").await, Ok(None));
    assert_eq!(store.get("profile-2").await, Ok(Some("two".to_owned())));
    // A key without an item counts as deleted.
    store.delete("profile-1").await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn put_replaces_the_item_of_the_old_application() {
    let fixture = fixture().await;
    seed(
        &fixture,
        plain_item("testapp/profile-1", "profile-1", b"old", "plaintext"),
    );
    register_seeded_items(&fixture).await;
    let store = store(&fixture);
    assert_eq!(store.get("profile-1").await, Ok(Some("old".to_owned())));
    store.put("profile-1", "new").await.unwrap();
    let items = records(&fixture);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].value, b"new");
    assert_eq!(store.get("profile-1").await, Ok(Some("new".to_owned())));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_reads_the_other_kinds_of_value() {
    let fixture = fixture().await;
    seed(&fixture, plain_item("a", "b64", b"c2VjcmV0IMOk", "base64"));
    seed(
        &fixture,
        plain_item("b", "bin", "raw \u{e4}".as_bytes(), "binary"),
    );
    register_seeded_items(&fixture).await;
    let store = store(&fixture);
    assert_eq!(store.get("b64").await, Ok(Some("secret \u{e4}".to_owned())));
    assert_eq!(store.get("bin").await, Ok(Some("raw \u{e4}".to_owned())));
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_removes_an_item_of_any_kind_and_keeps_other_items() {
    let fixture = fixture().await;
    seed(&fixture, plain_item("a", "gone", b"x", "base64"));
    let mut other = plain_item("c", "stay", b"y", "plaintext");
    other
        .attributes
        .insert("server".to_owned(), "other-app".to_owned());
    seed(&fixture, other);
    register_seeded_items(&fixture).await;
    store(&fixture).delete("gone").await.unwrap();
    let items = records(&fixture);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].attributes["user"], "stay");
}

#[tokio::test(flavor = "multi_thread")]
async fn unavailable_service_gives_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, address) = start_daemon(dir.path());
    let client = zbus::connection::Builder::address(address.as_str())
        .build()
        .await
        .unwrap();
    // No service owns org.freedesktop.secrets on this bus.
    let result = SecretServiceStore::with_connection("testapp", client)
        .get("profile-1")
        .await;
    drop(daemon);
    assert!(result.is_err());
}
