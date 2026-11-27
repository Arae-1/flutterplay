// SPDX-License-Identifier: GPL-3.0-or-later
//! Group discovery records, advertiser, browser, and optional mDNS-SD backend.

pub mod advertiser;
pub mod browser;
#[cfg(feature = "mdns")]
pub mod mdns;
pub mod record;

pub use advertiser::{AdvertiseError, AdvertiserConfig, GroupAdvertiser};
pub use browser::{Availability, BrowserChange, BrowserEntry, GroupBrowser};
pub use record::{
    GroupRecord, MAX_ENTRY_BYTES, MAX_NAME_BYTES, MDNS_SERVICE_TYPE, RECORD_VERSION, SERVICE_TYPE,
    TxtMap, from_txt, sanitize_group_name, to_txt,
};
