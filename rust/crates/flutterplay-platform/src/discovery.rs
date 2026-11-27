// SPDX-License-Identifier: GPL-3.0-or-later
//! Network service discovery traits and plain types.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

/// Service record found and resolved on the local network.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiscoveredService {
    /// Key that identifies this service on the network.
    pub key: String,
    pub host_name: String,
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub txt: BTreeMap<String, Vec<u8>>,
}

/// Event emitted by a discovery browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryEvent {
    ServiceResolved(DiscoveredService),
    ServiceRemoved(String),
}

/// Publishes one local-network service.
pub trait DiscoveryPublisher: Send + Sync {
    /// Publish the service, or publish it again with updated values.
    fn publish(&self, instance_name: &str, port: u16, txt: &BTreeMap<String, Vec<u8>>);
    /// Update the TXT entries of the published service.
    fn set_text(&self, txt: &BTreeMap<String, Vec<u8>>);
    /// Remove the service from the network.
    fn stop(&self);
    /// Set the listener that receives publish status updates.
    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>);
}

/// Browses for group services on the local network.
pub trait DiscoveryBrowser: Send + Sync {
    /// Start browsing. Return false when no discovery service is available.
    fn start(&self) -> bool;
    /// Stop browsing.
    fn stop(&self);
    /// Set the listener that receives resolved and removed service events.
    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>);
}
