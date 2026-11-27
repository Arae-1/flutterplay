// SPDX-License-Identifier: GPL-3.0-or-later
//! Group browser that tracks discovered groups and filters out the own group.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use flutterplay_platform::{DiscoveredService, DiscoveryBrowser, DiscoveryEvent};

use crate::record::{GroupRecord, RECORD_VERSION, from_txt};

/// Join availability status of a discovered group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Joinable,
    /// The group uses an unknown discovery format version.
    VersionMismatch,
    /// The host closed the join window.
    Locked,
}

/// One discovered group entry maintained by `GroupBrowser`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserEntry {
    pub service: DiscoveredService,
    pub record: GroupRecord,
}

impl BrowserEntry {
    /// Return the sanitized group name, or fall back to the host name when the name is empty.
    pub fn display_name(&self) -> &str {
        if self.record.name.is_empty() {
            &self.service.host_name
        } else {
            &self.record.name
        }
    }

    /// Return why this group can or cannot be joined.
    pub fn availability(&self) -> Availability {
        if self.record.version != RECORD_VERSION {
            Availability::VersionMismatch
        } else if self.record.locked {
            Availability::Locked
        } else {
            Availability::Joinable
        }
    }

    /// Return true when the group is joinable.
    pub fn is_joinable(&self) -> bool {
        self.availability() == Availability::Joinable
    }
}

/// Change notification emitted by `GroupBrowser`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserChange {
    Reset(Vec<BrowserEntry>),
    Inserted { index: usize, entry: BrowserEntry },
    Updated { index: usize, entry: BrowserEntry },
    Removed { index: usize, key: String },
}

type ChangeListener = Arc<dyn Fn(BrowserChange) + Send + Sync>;

#[derive(Default)]
struct BrowserState {
    entries: Vec<BrowserEntry>,
    own_group_id: Vec<u8>,
    services: BTreeMap<String, DiscoveredService>,
    listener: Option<ChangeListener>,
}

impl BrowserState {
    fn is_own(&self, record: &GroupRecord) -> bool {
        !self.own_group_id.is_empty() && record.group_id == self.own_group_id
    }

    fn index_of(&self, key: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.service.key == key)
    }

    fn remove_entry(&mut self, key: &str) -> Option<BrowserChange> {
        let row = self.index_of(key)?;
        self.entries.remove(row);
        Some(BrowserChange::Removed {
            index: row,
            key: key.to_owned(),
        })
    }
}

/// Maintains the list of open groups found on the local network.
pub struct GroupBrowser {
    backend: Arc<dyn DiscoveryBrowser>,
    state: Arc<Mutex<BrowserState>>,
}

impl GroupBrowser {
    /// Create a group browser connected to `backend`.
    pub fn new(backend: Arc<dyn DiscoveryBrowser>) -> Self {
        let state = Arc::new(Mutex::new(BrowserState::default()));
        let state_ref = Arc::clone(&state);
        backend.set_listener(Some(Arc::new(move |event| {
            Self::apply_event(&state_ref, event);
        })));
        Self { backend, state }
    }

    /// Start browsing for groups. Return false when no mDNS service is available.
    pub fn start(&self) -> bool {
        self.backend.start()
    }

    /// Stop browsing and clear all discovered groups.
    pub fn stop(&self) {
        self.backend.stop();
        let listener = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.entries.clear();
            guard.services.clear();
            guard.listener.clone()
        };
        if let Some(cb) = listener {
            cb(BrowserChange::Reset(Vec::new()));
        }
    }

    /// Set the own group identifier so that the browser hides its own advertisement.
    pub fn set_own_group_id(&self, group_id: Vec<u8>) {
        let (listener, entries) = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if group_id == guard.own_group_id {
                return;
            }
            guard.own_group_id = group_id;
            guard.entries.clear();
            let mut rebuilt = Vec::new();
            for service in guard.services.values() {
                if let Some(record) = from_txt(&service.txt)
                    && !guard.is_own(&record)
                {
                    rebuilt.push(BrowserEntry {
                        service: service.clone(),
                        record,
                    });
                }
            }
            guard.entries = rebuilt.clone();
            (guard.listener.clone(), rebuilt)
        };
        if let Some(cb) = listener {
            cb(BrowserChange::Reset(entries));
        }
    }

    /// Set the listener that receives list change notifications.
    pub fn set_change_listener(&self, listener: Option<ChangeListener>) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.listener = listener;
    }

    /// Apply one discovery event directly.
    pub fn handle_event(&self, event: DiscoveryEvent) {
        Self::apply_event(&self.state, event);
    }

    /// Return a snapshot of the current group entries.
    pub fn entries(&self) -> Vec<BrowserEntry> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.entries.clone()
    }

    /// Return the number of visible group entries.
    pub fn len(&self) -> usize {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.entries.len()
    }

    /// Return true when no visible group entry exists.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Return the entry at `index`, if present.
    pub fn get(&self, index: usize) -> Option<BrowserEntry> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.entries.get(index).cloned()
    }

    fn apply_event(state: &Arc<Mutex<BrowserState>>, event: DiscoveryEvent) {
        let (listener, change) = {
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            let change = match event {
                DiscoveryEvent::ServiceResolved(service) => {
                    guard.services.insert(service.key.clone(), service.clone());
                    let record = from_txt(&service.txt);
                    match record {
                        Some(record) if !guard.is_own(&record) => {
                            if let Some(row) = guard.index_of(&service.key) {
                                if guard.entries[row].service == service {
                                    None
                                } else {
                                    let entry = BrowserEntry { service, record };
                                    guard.entries[row] = entry.clone();
                                    Some(BrowserChange::Updated { index: row, entry })
                                }
                            } else {
                                let index = guard.entries.len();
                                let entry = BrowserEntry { service, record };
                                guard.entries.push(entry.clone());
                                Some(BrowserChange::Inserted { index, entry })
                            }
                        }
                        _ => guard.remove_entry(&service.key),
                    }
                }
                DiscoveryEvent::ServiceRemoved(key) => {
                    guard.services.remove(&key);
                    guard.remove_entry(&key)
                }
            };
            (guard.listener.clone(), change)
        };
        if let (Some(cb), Some(change)) = (listener, change) {
            cb(change);
        }
    }
}

impl Drop for GroupBrowser {
    fn drop(&mut self) {
        self.backend.set_listener(None);
    }
}
