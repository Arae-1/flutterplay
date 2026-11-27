// SPDX-License-Identifier: GPL-3.0-or-later
//! Desktop and mobile notification trait and plain types.

/// Category of a user notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Song,
    Error,
    GroupMember,
    GroupSuggestion,
    GroupNotice,
    GroupError,
}

/// Data for one user notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub kind: NotificationKind,
    pub title: String,
    pub body: String,
    /// Optional encoded image bytes for the cover art.
    pub image_bytes: Option<Vec<u8>>,
}

/// Sends notifications through the platform notification service.
pub trait Notifier: Send + Sync {
    fn notify(&self, notification: Notification);
}
