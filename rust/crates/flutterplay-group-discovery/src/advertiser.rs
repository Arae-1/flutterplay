// SPDX-License-Identifier: GPL-3.0-or-later
//! Group advertiser that drives a `DiscoveryPublisher`.

use std::sync::{Arc, Mutex};

use flutterplay_platform::DiscoveryPublisher;

use crate::record::{GroupRecord, encode_hex_prefix, sanitize_group_name, to_txt};

/// Error reported when the group cannot be announced on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvertiseError {
    /// Publishing the service announcement failed.
    PublishFailed,
}

/// Initial configuration for announcing a group.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdvertiserConfig {
    /// Random group identifier used by the local browser to ignore its own announcement.
    pub group_id: Vec<u8>,
    /// Display name chosen by the host. The advertiser sanitizes this value.
    pub group_name: String,
}

type ErrorListener = Arc<dyn Fn(AdvertiseError) + Send + Sync>;

#[derive(Default)]
struct AdvertiserState {
    record: GroupRecord,
    active: bool,
    error_listener: Option<ErrorListener>,
}

/// Announces an open group on the local network through a `DiscoveryPublisher`.
pub struct GroupAdvertiser {
    publisher: Arc<dyn DiscoveryPublisher>,
    state: Arc<Mutex<AdvertiserState>>,
}

impl GroupAdvertiser {
    /// Create a group advertiser backed by `publisher`.
    pub fn new(publisher: Arc<dyn DiscoveryPublisher>) -> Self {
        let state = Arc::new(Mutex::new(AdvertiserState::default()));
        let state_ref = Arc::clone(&state);
        publisher.set_listener(Some(Arc::new(move |success| {
            if success {
                return;
            }
            let listener = {
                let mut guard = state_ref.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.active {
                    None
                } else {
                    guard.active = false;
                    guard.error_listener.clone()
                }
            };
            if let Some(cb) = listener {
                cb(AdvertiseError::PublishFailed);
            }
        })));
        Self { publisher, state }
    }

    /// Set the callback invoked when publishing fails on the network.
    pub fn set_error_listener(&self, listener: Option<ErrorListener>) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.error_listener = listener;
    }

    /// Announce the group on `port`.
    ///
    /// Return `false` when the record does not fit into a TXT entry.
    pub fn start(&self, config: AdvertiserConfig, port: u16) -> bool {
        self.stop();

        let record = GroupRecord {
            name: sanitize_group_name(&config.group_name),
            group_id: config.group_id,
            member_count: 1,
            ..GroupRecord::default()
        };

        let Some(txt) = to_txt(&record) else {
            return false;
        };

        let instance = format!("flutterplay-{}", encode_hex_prefix(&record.group_id, 8));
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.record = record;
            guard.active = true;
        }
        self.publisher.publish(&instance, port, &txt);
        true
    }

    /// Remove the group announcement from the network.
    pub fn stop(&self) {
        let was_active = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.active {
                false
            } else {
                guard.active = false;
                true
            }
        };
        if was_active {
            self.publisher.stop();
        }
    }

    /// Return true while the group announcement is active.
    pub fn is_active(&self) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.active
    }

    /// Update the announced group name after sanitization.
    pub fn set_group_name(&self, name: &str) {
        let clean = sanitize_group_name(name);
        let txt = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if clean == guard.record.name {
                return;
            }
            guard.record.name = clean;
            if !guard.active {
                return;
            }
            to_txt(&guard.record)
        };
        if let Some(txt) = txt {
            self.publisher.set_text(&txt);
        }
    }

    /// Update the announced member count.
    pub fn set_member_count(&self, count: i32) {
        let txt = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if count == guard.record.member_count {
                return;
            }
            guard.record.member_count = count;
            if !guard.active {
                return;
            }
            to_txt(&guard.record)
        };
        if let Some(txt) = txt {
            self.publisher.set_text(&txt);
        }
    }

    /// Update whether the join window is locked.
    pub fn set_locked(&self, locked: bool) {
        let txt = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if locked == guard.record.locked {
                return;
            }
            guard.record.locked = locked;
            if !guard.active {
                return;
            }
            to_txt(&guard.record)
        };
        if let Some(txt) = txt {
            self.publisher.set_text(&txt);
        }
    }

    /// Return the current sanitized group name.
    pub fn group_name(&self) -> String {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.record.name.clone()
    }

    /// Return the current member count.
    pub fn member_count(&self) -> i32 {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.record.member_count
    }

    /// Return whether the join window is locked.
    pub fn is_locked(&self) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.record.locked
    }
}

impl Drop for GroupAdvertiser {
    fn drop(&mut self) {
        self.stop();
        self.publisher.set_listener(None);
    }
}
