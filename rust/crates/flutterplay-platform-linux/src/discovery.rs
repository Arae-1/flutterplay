// SPDX-License-Identifier: GPL-3.0-or-later
//! Group discovery and the group clock for Linux.
//!
//! The publisher and the browser use `mdns-sd` through `flutterplay_group_discovery`.
//! That crate uses the service type `_flutterplay._tcp` and the TXT keys of the C++ backend.
//! The clock reads `CLOCK_MONOTONIC_RAW`, as the C++ `SystemClock` does.

use std::collections::BTreeMap;
use std::sync::Arc;

use flutterplay_core::{GroupClock, GroupPlatform};
use flutterplay_group_discovery::mdns::{MdnsBrowser, MdnsPublisher};
use flutterplay_group_sync::Clock;
use flutterplay_platform::{DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher};
use mdns_sd::ServiceDaemon;

/// The publisher part of the group platform.
type PublisherPart = Arc<dyn DiscoveryPublisher>;
/// The browser part of the group platform.
type BrowserPart = Arc<dyn DiscoveryBrowser>;

/// The system clock of the group. It reads `CLOCK_MONOTONIC_RAW` in nanoseconds.
#[derive(Debug, Clone, Copy, Default)]
pub struct MonotonicRawClock;

impl Clock for MonotonicRawClock {
    fn now_ns(&self) -> i64 {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid timespec that lives for the call.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &raw mut time) };
        if status != 0 {
            return 0;
        }
        time.tv_sec * 1_000_000_000 + time.tv_nsec
    }
}

/// Stops the mDNS daemon when the last user of it drops.
struct DaemonOwner(ServiceDaemon);

impl Drop for DaemonOwner {
    fn drop(&mut self) {
        // The daemon thread runs until it gets the shutdown command. A failed shutdown leaves no
        // resource to free.
        let _ = self.0.shutdown();
    }
}

/// Publishes the group. It delegates to `MdnsPublisher` and keeps the daemon running.
pub struct LinuxPublisher {
    inner: MdnsPublisher,
    // Declared after `inner`, so `inner` drops first.
    _daemon: Arc<DaemonOwner>,
}

impl DiscoveryPublisher for LinuxPublisher {
    fn publish(&self, instance_name: &str, port: u16, txt: &BTreeMap<String, Vec<u8>>) {
        self.inner.publish(instance_name, port, txt);
    }

    fn set_text(&self, txt: &BTreeMap<String, Vec<u8>>) {
        self.inner.set_text(txt);
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
        self.inner.set_listener(listener);
    }
}

/// Browses for groups. It delegates to `MdnsBrowser` and keeps the daemon running.
pub struct LinuxBrowser {
    inner: MdnsBrowser,
    // Declared after `inner`, so `inner` drops first.
    _daemon: Arc<DaemonOwner>,
}

impl DiscoveryBrowser for LinuxBrowser {
    fn start(&self) -> bool {
        self.inner.start()
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>) {
        self.inner.set_listener(listener);
    }
}

/// Builds the group platform of Linux. It uses a new mDNS daemon on the default port.
pub fn group_platform() -> GroupPlatform {
    group_platform_with_daemon(ServiceDaemon::new)
}

/// Builds the group platform with the daemon that `make_daemon` gives.
///
/// The clock is always set. When `make_daemon` fails, the publisher and the browser are `None`.
/// The core then cannot host or search, as the C++ backend cannot without a working mDNS service.
pub fn group_platform_with_daemon<F>(make_daemon: F) -> GroupPlatform
where
    F: FnOnce() -> Result<ServiceDaemon, mdns_sd::Error>,
{
    let clock: GroupClock = Arc::new(MonotonicRawClock);
    let (publisher, browser): (Option<PublisherPart>, Option<BrowserPart>) = match make_daemon() {
        Ok(daemon) => {
            let owner = Arc::new(DaemonOwner(daemon.clone()));
            let publisher = LinuxPublisher {
                inner: MdnsPublisher::with_daemon(daemon.clone()),
                _daemon: Arc::clone(&owner),
            };
            let browser = LinuxBrowser {
                inner: MdnsBrowser::with_daemon(daemon),
                _daemon: owner,
            };
            (Some(Arc::new(publisher)), Some(Arc::new(browser)))
        }
        Err(_) => (None, None),
    };
    GroupPlatform {
        clock,
        publisher,
        browser,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_group_discovery::{
        GroupRecord, MDNS_SERVICE_TYPE, RECORD_VERSION, SERVICE_TYPE, to_txt,
    };

    #[test]
    fn service_type_matches_the_c_plus_plus_backend() {
        // The C++ backend uses `_flutterplay._tcp`. The mDNS name adds the domain.
        assert_eq!(SERVICE_TYPE, "_flutterplay._tcp");
        assert_eq!(MDNS_SERVICE_TYPE, "_flutterplay._tcp.local.");
    }

    #[test]
    fn monotonic_raw_clock_gives_positive_non_decreasing_readings() {
        let clock = MonotonicRawClock;
        let first = clock.now_ns();
        assert!(first > 0);
        let mut previous = first;
        for _ in 0..1000 {
            let now = clock.now_ns();
            assert!(now >= previous);
            previous = now;
        }
    }

    #[test]
    fn group_platform_keeps_the_clock_when_the_daemon_fails() {
        let platform = group_platform_with_daemon(|| Err(mdns_sd::Error::Msg("no daemon".into())));
        assert!(platform.publisher.is_none());
        assert!(platform.browser.is_none());
        assert!(platform.clock.now_ns() > 0);
    }

    /// Needs an isolated network namespace.
    /// Publishing and browsing send multicast packets on the real interfaces of the host.
    /// Run it with `cargo test -- --ignored` inside `unshare -rn` with the loopback interface up.
    #[test]
    #[ignore = "sends multicast on real interfaces; needs an isolated network namespace"]
    fn publish_resolve_and_txt_update_over_mdns() {
        const TEST_PORT: u16 = 5462;
        let publish_side = group_platform_with_daemon(|| ServiceDaemon::new_with_port(TEST_PORT));
        let browse_side = group_platform_with_daemon(|| ServiceDaemon::new_with_port(TEST_PORT));
        let (Some(publisher), Some(browser)) = (publish_side.publisher, browse_side.browser) else {
            panic!("the mDNS daemon must start in the test namespace");
        };

        let (tx, rx) = std::sync::mpsc::channel();
        browser.set_listener(Some(Arc::new(move |event| {
            let _ = tx.send(event);
        })));
        assert!(browser.start());

        let mut record = GroupRecord {
            version: RECORD_VERSION,
            name: "Sandbox Room".to_owned(),
            group_id: vec![0x42; 16],
            member_count: 1,
            locked: false,
        };
        let txt = to_txt(&record).expect("valid TXT map");
        publisher.publish("flutterplay-42424242", 4321, &txt);

        let wait_for = |want_members: &str| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
                if let Ok(DiscoveryEvent::ServiceResolved(found)) = rx.recv_timeout(left)
                    && found.port == 4321
                    && found.txt.get("n").map(Vec::as_slice) == Some(want_members.as_bytes())
                {
                    return true;
                }
            }
            false
        };
        assert!(
            wait_for("1"),
            "the service must resolve with its TXT entries"
        );

        // mdns-sd reports a TXT-only change as a new resolved event. The C++ backend polls for it.
        record.member_count = 2;
        publisher.set_text(&to_txt(&record).expect("valid TXT map"));
        assert!(wait_for("2"), "the TXT update must resolve again");

        browser.stop();
        publisher.stop();
    }
}
