// SPDX-License-Identifier: GPL-3.0-or-later
//! Network connectivity and multicast lock traits.

use std::sync::Arc;

/// Current network status reported by the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetworkStatus {
    #[default]
    Unknown,
    Offline,
    Online,
    Metered,
}

/// Provides network connectivity updates and optional multicast lock acquisition.
pub trait NetworkState: Send + Sync {
    fn status(&self) -> NetworkStatus;
    fn is_online(&self) -> bool {
        matches!(
            self.status(),
            NetworkStatus::Online | NetworkStatus::Metered
        )
    }
    fn set_listener(&self, listener: Option<Arc<dyn Fn(NetworkStatus) + Send + Sync>>);
    /// Acquire a platform multicast lock when required for mDNS browsing.
    fn acquire_multicast_lock(&self) -> Option<Box<dyn Send + Sync>> {
        None
    }
}
