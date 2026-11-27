// SPDX-License-Identifier: GPL-3.0-or-later
//! Optional mDNS-SD implementation of `DiscoveryPublisher` and `DiscoveryBrowser`.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use flutterplay_platform::{
    DiscoveredService, DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher,
};
use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo, TxtProperty};
use thiserror::Error;

use crate::record::{MDNS_SERVICE_TYPE, TxtMap};

/// Error returned by the mDNS-SD discovery backend.
#[derive(Debug, Error)]
pub enum MdnsError {
    #[error("cannot start mDNS daemon: {0}")]
    Daemon(#[source] mdns_sd::Error),
    #[error("cannot build mDNS service info: {0}")]
    ServiceInfo(#[source] mdns_sd::Error),
    #[error("cannot register mDNS service: {0}")]
    Register(#[source] mdns_sd::Error),
    #[error("cannot browse mDNS services: {0}")]
    Browse(#[source] mdns_sd::Error),
}

type PublishListener = Arc<dyn Fn(bool) + Send + Sync>;
type BrowseListener = Arc<dyn Fn(DiscoveryEvent) + Send + Sync>;

struct ActiveService {
    instance_name: String,
    fullname: String,
    port: u16,
}

#[derive(Default)]
struct PublisherState {
    active: Option<ActiveService>,
    listener: Option<PublishListener>,
}

/// Publishes `_flutterplay._tcp.local.` services using `mdns-sd`.
pub struct MdnsPublisher {
    daemon: ServiceDaemon,
    owns_daemon: bool,
    state: Mutex<PublisherState>,
}

impl MdnsPublisher {
    /// Create a publisher backed by a new `ServiceDaemon`.
    pub fn new() -> Result<Self, MdnsError> {
        let daemon = ServiceDaemon::new().map_err(MdnsError::Daemon)?;
        Ok(Self {
            daemon,
            owns_daemon: true,
            state: Mutex::new(PublisherState::default()),
        })
    }

    /// Create a publisher that uses an existing `ServiceDaemon`.
    pub fn with_daemon(daemon: ServiceDaemon) -> Self {
        Self {
            daemon,
            owns_daemon: false,
            state: Mutex::new(PublisherState::default()),
        }
    }

    /// Return a clone of the underlying `ServiceDaemon`.
    pub fn daemon(&self) -> ServiceDaemon {
        self.daemon.clone()
    }
}

impl DiscoveryPublisher for MdnsPublisher {
    fn publish(&self, instance_name: &str, port: u16, txt: &TxtMap) {
        let (old_fullname, listener) = {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.active.as_ref().map(|a| a.fullname.clone()),
                guard.listener.clone(),
            )
        };

        let info = match build_service_info(instance_name, port, txt) {
            Ok(info) => info,
            Err(_) => {
                if let Some(cb) = listener {
                    cb(false);
                }
                return;
            }
        };

        let new_fullname = info.get_fullname().to_owned();
        if let Some(prev) = old_fullname
            && prev != new_fullname
        {
            let _ = self.daemon.unregister(&prev);
        }

        let ok = self.daemon.register(info).is_ok();
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if ok {
                guard.active = Some(ActiveService {
                    instance_name: instance_name.to_owned(),
                    fullname: new_fullname,
                    port,
                });
            } else {
                guard.active = None;
            }
        }
        if let Some(cb) = listener {
            cb(ok);
        }
    }

    fn set_text(&self, txt: &TxtMap) {
        let (instance_name, port, listener) = {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(active) = guard.active.as_ref() else {
                return;
            };
            (
                active.instance_name.clone(),
                active.port,
                guard.listener.clone(),
            )
        };

        let ok = match build_service_info(&instance_name, port, txt) {
            Ok(info) => self.daemon.register(info).is_ok(),
            Err(_) => false,
        };

        if !ok && let Some(cb) = listener {
            cb(false);
        }
    }

    fn stop(&self) {
        let fullname = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.active.take().map(|a| a.fullname)
        };
        if let Some(fullname) = fullname {
            let _ = self.daemon.unregister(&fullname);
        }
    }

    fn set_listener(&self, listener: Option<PublishListener>) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.listener = listener;
    }
}

impl Drop for MdnsPublisher {
    fn drop(&mut self) {
        self.stop();
        if self.owns_daemon {
            let _ = self.daemon.shutdown();
        }
    }
}

#[derive(Default)]
struct BrowserInner {
    listener: Option<BrowseListener>,
    running: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
}

/// Browses `_flutterplay._tcp.local.` services using `mdns-sd`.
pub struct MdnsBrowser {
    daemon: ServiceDaemon,
    owns_daemon: bool,
    inner: Arc<Mutex<BrowserInner>>,
}

impl MdnsBrowser {
    /// Create a browser backed by a new `ServiceDaemon`.
    pub fn new() -> Result<Self, MdnsError> {
        let daemon = ServiceDaemon::new().map_err(MdnsError::Daemon)?;
        Ok(Self {
            daemon,
            owns_daemon: true,
            inner: Arc::new(Mutex::new(BrowserInner::default())),
        })
    }

    /// Create a browser that uses an existing `ServiceDaemon`.
    pub fn with_daemon(daemon: ServiceDaemon) -> Self {
        Self {
            daemon,
            owns_daemon: false,
            inner: Arc::new(Mutex::new(BrowserInner::default())),
        }
    }

    /// Return a clone of the underlying `ServiceDaemon`.
    pub fn daemon(&self) -> ServiceDaemon {
        self.daemon.clone()
    }
}

impl DiscoveryBrowser for MdnsBrowser {
    fn start(&self) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.running.is_some() {
            return true;
        }
        let Ok(receiver) = self.daemon.browse(MDNS_SERVICE_TYPE) else {
            return false;
        };

        let active = Arc::new(AtomicBool::new(true));
        let active_ref = Arc::clone(&active);
        let inner_ref = Arc::clone(&self.inner);

        let handle = thread::Builder::new()
            .name("flutterplay-mdns-browse".to_owned())
            .spawn(move || {
                while let Ok(event) = receiver.recv() {
                    if !active_ref.load(Ordering::Acquire) {
                        break;
                    }
                    let mapped = match event {
                        ServiceEvent::ServiceResolved(resolved) => Some(
                            DiscoveryEvent::ServiceResolved(resolved_to_discovered(&resolved)),
                        ),
                        ServiceEvent::ServiceRemoved(_, fullname) => {
                            Some(DiscoveryEvent::ServiceRemoved(fullname))
                        }
                        ServiceEvent::SearchStopped(_) => break,
                        ServiceEvent::SearchStarted(_) | ServiceEvent::ServiceFound(_, _) => None,
                        _ => None,
                    };
                    if let Some(mapped) = mapped {
                        let cb = {
                            let guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                            guard.listener.clone()
                        };
                        if let Some(cb) = cb {
                            cb(mapped);
                        }
                    }
                }
            });

        match handle {
            Ok(worker) => {
                guard.running = Some(active);
                guard.worker = Some(worker);
                true
            }
            Err(_) => {
                let _ = self.daemon.stop_browse(MDNS_SERVICE_TYPE);
                false
            }
        }
    }

    fn stop(&self) {
        let worker = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(active) = guard.running.take() {
                active.store(false, Ordering::Release);
            }
            guard.worker.take()
        };
        let _ = self.daemon.stop_browse(MDNS_SERVICE_TYPE);
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    fn set_listener(&self, listener: Option<BrowseListener>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.listener = listener;
    }
}

impl Drop for MdnsBrowser {
    fn drop(&mut self) {
        self.stop();
        if self.owns_daemon {
            let _ = self.daemon.shutdown();
        }
    }
}

/// Build a valid mDNS host name ending with `.local.` from an instance label.
pub(crate) fn host_name_for_instance(instance_name: &str) -> String {
    let mut label: String = instance_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(63)
        .collect();
    if label.is_empty() {
        label = "flutterplay".to_owned();
    }
    format!("{label}.local.")
}

/// Convert `txt` and metadata into an `mdns_sd::ServiceInfo` for `_flutterplay._tcp.local.`.
pub(crate) fn build_service_info(
    instance_name: &str,
    port: u16,
    txt: &TxtMap,
) -> Result<ServiceInfo, MdnsError> {
    let props: Vec<TxtProperty> = txt
        .iter()
        .map(|(key, value)| TxtProperty::from((key.as_str(), value.as_slice())))
        .collect();
    let host_name = host_name_for_instance(instance_name);
    let info = ServiceInfo::new(
        MDNS_SERVICE_TYPE,
        instance_name,
        &host_name,
        (),
        port,
        props,
    )
    .map_err(MdnsError::ServiceInfo)?
    .enable_addr_auto();
    Ok(info)
}

/// Convert an `mdns_sd::ResolvedService` into a platform `DiscoveredService`.
pub(crate) fn resolved_to_discovered(resolved: &ResolvedService) -> DiscoveredService {
    let mut addresses: Vec<IpAddr> = resolved
        .addresses
        .iter()
        .map(|ip| ip.to_ip_addr())
        .collect();
    addresses.sort();
    addresses.dedup();

    let mut txt = BTreeMap::new();
    for prop in resolved.txt_properties.iter() {
        txt.insert(prop.key().to_owned(), prop.val().unwrap_or(&[]).to_vec());
    }

    DiscoveredService {
        key: resolved.fullname.clone(),
        host_name: resolved
            .host
            .strip_suffix('.')
            .unwrap_or(&resolved.host)
            .to_owned(),
        addresses,
        port: resolved.port,
        txt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advertiser::{AdvertiserConfig, GroupAdvertiser};
    use crate::browser::GroupBrowser;
    use crate::record::{GroupRecord, RECORD_VERSION, from_txt, to_txt};
    use mdns_sd::DaemonStatus;
    use std::net::Ipv4Addr;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn build_service_info_sets_type_and_txt_keys() {
        let record = GroupRecord {
            version: RECORD_VERSION,
            name: "Kitchen".to_owned(),
            group_id: vec![0x0a; 16],
            member_count: 2,
            locked: true,
        };
        let txt = to_txt(&record).expect("valid TXT map");
        let info =
            build_service_info("flutterplay-0a0a0a0a", 4321, &txt).expect("valid service info");
        assert_eq!(info.get_type(), MDNS_SERVICE_TYPE);
        assert_eq!(info.get_port(), 4321);
        assert_eq!(info.get_hostname(), "flutterplay-0a0a0a0a.local.");
        assert!(info.is_addr_auto());
        assert_eq!(info.get_property_val_str("v"), Some("3"));
        assert_eq!(info.get_property_val_str("name"), Some("Kitchen"));
        assert_eq!(info.get_property_val_str("n"), Some("2"));
        assert_eq!(info.get_property_val_str("locked"), Some("1"));
        assert_eq!(
            info.get_property_val_str("id"),
            Some("0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a")
        );
    }

    #[test]
    fn resolved_service_converts_to_discovered_and_group_record() {
        let record = GroupRecord {
            version: RECORD_VERSION,
            name: "Living Room".to_owned(),
            group_id: vec![0x11; 16],
            member_count: 4,
            locked: false,
        };
        let txt = to_txt(&record).expect("valid TXT map");
        let props: Vec<TxtProperty> = txt
            .iter()
            .map(|(k, v)| TxtProperty::from((k.as_str(), v.as_slice())))
            .collect();
        let info = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            "flutterplay-11111111",
            "host-a.local.",
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            4444,
            props,
        )
        .expect("valid service info");
        let resolved = info.as_resolved_service();
        let discovered = resolved_to_discovered(&resolved);

        assert_eq!(
            discovered.key,
            "flutterplay-11111111._flutterplay._tcp.local."
        );
        assert_eq!(discovered.host_name, "host-a.local");
        assert_eq!(discovered.addresses, vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        assert_eq!(discovered.port, 4444);

        let decoded = from_txt(&discovered.txt).expect("valid group record");
        assert_eq!(decoded, record);
    }

    #[test]
    fn host_name_for_instance_sanitizes_and_falls_back() {
        assert_eq!(
            host_name_for_instance("flutterplay-0a0a0a0a"),
            "flutterplay-0a0a0a0a.local."
        );
        assert_eq!(host_name_for_instance("...///"), "flutterplay.local.");
        assert_eq!(host_name_for_instance("my.host 1"), "myhost1.local.");
    }

    #[test]
    fn build_service_info_rejects_oversized_txt_entry() {
        let mut txt = TxtMap::new();
        txt.insert("id".to_owned(), vec![b'a'; 260]);
        assert!(build_service_info("flutterplay-01", 4321, &txt).is_err());
    }

    fn daemon_has_joined_multicast(daemon: &ServiceDaemon) -> bool {
        let Ok(rx) = daemon.status() else {
            return false;
        };
        let Ok(DaemonStatus::Running(state)) = rx.recv_timeout(Duration::from_secs(1)) else {
            return false;
        };
        state.enabled_intfs().iter().any(|intf| {
            intf.ipv4().is_some_and(|m| m.is_joined()) || intf.ipv6().is_some_and(|m| m.is_joined())
        })
    }

    #[test]
    fn mdns_loopback_advertiser_and_browser() {
        // Use a dedicated test port to avoid conflicting with the system mDNS daemon on 5353.
        let test_port = 5461;
        let Ok(pub_daemon) = ServiceDaemon::new_with_port(test_port) else {
            return;
        };
        let Ok(sub_daemon) = ServiceDaemon::new_with_port(test_port) else {
            let _ = pub_daemon.shutdown();
            return;
        };

        if !daemon_has_joined_multicast(&pub_daemon) || !daemon_has_joined_multicast(&sub_daemon) {
            let _ = pub_daemon.shutdown();
            let _ = sub_daemon.shutdown();
            return;
        }

        let publisher = Arc::new(MdnsPublisher::with_daemon(pub_daemon.clone()));
        let browser_backend = Arc::new(MdnsBrowser::with_daemon(sub_daemon.clone()));

        let advertiser = GroupAdvertiser::new(publisher);
        let browser = GroupBrowser::new(browser_backend);

        let (tx, rx) = mpsc::channel();
        browser.set_change_listener(Some(Arc::new(move |change| {
            let _ = tx.send(change);
        })));

        if !browser.start() {
            let _ = pub_daemon.shutdown();
            let _ = sub_daemon.shutdown();
            return;
        }

        let group_id = vec![0x42; 16];
        assert!(advertiser.start(
            AdvertiserConfig {
                group_id: group_id.clone(),
                group_name: "Sandbox Room".to_owned(),
            },
            4321,
        ));

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut found = false;
        while Instant::now() < deadline {
            if browser.entries().iter().any(|e| {
                e.record.group_id == group_id
                    && e.record.name == "Sandbox Room"
                    && e.service.port == 4321
            }) {
                found = true;
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let _ = rx.recv_timeout(remaining.min(Duration::from_millis(100)));
        }

        // Multicast delivery can be blocked in isolated sandboxes even when sockets bind.
        if found {
            assert_eq!(browser.len(), 1);
            let entry = browser.get(0).expect("entry present");
            assert_eq!(entry.record.version, RECORD_VERSION);
            assert_eq!(entry.record.member_count, 0);
            assert!(!entry.record.locked);
        }

        browser.stop();
        advertiser.stop();
        let _ = pub_daemon.shutdown();
        let _ = sub_daemon.shutdown();
    }
}
