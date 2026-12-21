// SPDX-License-Identifier: GPL-3.0-or-later
//! The messages for the user. The core sends many updates that say that something did not work, or that it did not do what
//! the user asked. This module keeps the ones that the screens of the app can cause, and turns each one into a `NoticeView`.
//! The UI shows each `NoticeView` as a short message. The detail text of a failure is not part of it: it can name the server.

use flutterplay_core::{
    CoreError, ErrorCode, MarkChange, MarkFailure, Notice, NoticeCode, PlaylistEvent, Update,
};
use flutterplay_types::ErrorKind;

use crate::offline::{PinFailReason, PinKindView};

/// Why a write did not work. The UI chooses its text from this value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FailureReason {
    /// The server did not answer: no connection, a time-out, or the app is offline.
    Unreachable,
    /// The server answered and did not accept the change.
    Refused,
}

impl From<&CoreError> for FailureReason {
    fn from(error: &CoreError) -> Self {
        match error.code {
            ErrorCode::Api(ErrorKind::Network | ErrorKind::Offline)
            | ErrorCode::Offline
            | ErrorCode::NoServer => Self::Unreachable,
            _ => Self::Refused,
        }
    }
}

/// One message for the user.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum NoticeView {
    /// A write to a playlist did not work (create, rename, delete, add, remove, move, public). The playlist is as it was on the server.
    PlaylistFailed { reason: FailureReason },
    /// The server did not store the favourite mark. The core put the old mark back.
    FavouriteFailed { reason: FailureReason },
    /// The server did not store the rating. The core put the old rating back.
    RatingFailed { reason: FailureReason },
    /// The server stored songs in a playlist. `name` is empty when the cache has no name.
    SongsAdded { name: String, count: u32 },
    /// A smart playlist was updated on the server.
    SmartPlaylistUpdated { name: String },
    /// The queue skipped songs that cannot play.
    SongsSkipped { count: u32 },
    /// No song of the request can play.
    NoSongCanPlay,
    /// The action needs the server, and the app is offline.
    OfflineNotPossible,
    /// An item did not become available offline. The UI finds the name of the item by its kind and id.
    PinFailed {
        kind: PinKindView,
        id: String,
        reason: PinFailReason,
    },
    /// The core queued songs for a new download in the quality of the settings.
    RedownloadQueued { count: u32 },
    /// All songs have the quality of the settings already.
    RedownloadNothingToDo,
    /// The new downloads could not start.
    RedownloadFailed,
    /// A probe of the server that the user started ("Go online") got no answer.
    GoOnlineFailed,
    /// The server has no song that is like the song of "Play similar". The queue did not change.
    NoSimilarSongs,
    /// The server did not answer the request of "Play similar", or it refused. The queue did not change.
    SimilarFailed,
    /// A bookmark was saved on the server.
    BookmarkSaved,
    /// A bookmark was deleted on the server.
    BookmarkDeleted,
    /// Creating or deleting a bookmark failed.
    BookmarkFailed { reason: FailureReason },
    /// A radio station was created on the server.
    RadioStationCreated,
    /// A radio station was updated on the server.
    RadioStationUpdated,
    /// A radio station was deleted on the server.
    RadioStationDeleted,
    /// Creating, updating, or deleting a radio station failed.
    RadioStationFailed { reason: FailureReason },
    /// The radio stream address is not valid.
    RadioAddressInvalid,
    /// The radio station name or stream address is missing or not valid.
    RadioInputInvalid,
    /// The radio station homepage address is not valid.
    RadioHomePageInvalid,
    /// Action is not available while in a group.
    NotAvailableInGroup,
    /// Only the host controls this group.
    HostControlsGroup,
}

/// The message for an update of the core, or `None` when the update is no message.
///
/// The updates of the features that the app does not have stay out:
/// the choice of the folder of the offline files. The app has no command that can cause them.
/// A feature that adds such a command shall add its message here.
pub fn notice_of_update(update: &Update) -> Option<NoticeView> {
    match update {
        Update::PlaylistFailed(error) => Some(NoticeView::PlaylistFailed {
            reason: error.into(),
        }),
        Update::PlaylistDone(PlaylistEvent::SongsAdded { name, count, .. }) => {
            Some(NoticeView::SongsAdded {
                name: name.clone(),
                count: u32::try_from(*count).unwrap_or(u32::MAX),
            })
        }
        Update::PlaylistDone(PlaylistEvent::SmartUpdated { name, .. }) => {
            Some(NoticeView::SmartPlaylistUpdated { name: name.clone() })
        }
        Update::MarkFailed(failure) => Some(mark_notice(failure)),
        Update::PinFailed(failure) => {
            PinFailReason::of(failure.error).map(|reason| NoticeView::PinFailed {
                kind: failure.kind.into(),
                id: failure.item_id.clone(),
                reason,
            })
        }
        Update::Notice(notice) => notice_of_code(notice),
        Update::GoOnlineFailed(_) => Some(NoticeView::GoOnlineFailed),
        Update::SimilarSongsFailed(_) => Some(NoticeView::SimilarFailed),
        Update::BookmarkFailed(error) => Some(NoticeView::BookmarkFailed {
            reason: error.into(),
        }),
        Update::RadioStationFailed(error) => Some(NoticeView::RadioStationFailed {
            reason: error.into(),
        }),
        _ => None,
    }
}

fn mark_notice(failure: &MarkFailure) -> NoticeView {
    let reason = FailureReason::from(&failure.error);
    match failure.change {
        MarkChange::Star | MarkChange::Unstar => NoticeView::FavouriteFailed { reason },
        MarkChange::Rating => NoticeView::RatingFailed { reason },
    }
}

/// The message for a notice of the core. The list has no `_` arm: a new code of the core needs a decision here.
fn notice_of_code(notice: &Notice) -> Option<NoticeView> {
    match notice.code {
        NoticeCode::SongsSkipped => Some(NoticeView::SongsSkipped {
            count: notice.detail.parse().unwrap_or(0),
        }),
        NoticeCode::NoSongCanPlay => Some(NoticeView::NoSongCanPlay),
        // "Play similar" needs the server, so the offline message is the right one.
        NoticeCode::OfflineNotPossible | NoticeCode::SimilarOffline => {
            Some(NoticeView::OfflineNotPossible)
        }
        NoticeCode::NoSimilarSongs => Some(NoticeView::NoSimilarSongs),
        NoticeCode::RedownloadQueued => Some(NoticeView::RedownloadQueued {
            count: notice.detail.parse().unwrap_or(0),
        }),
        NoticeCode::RedownloadNothingToDo => Some(NoticeView::RedownloadNothingToDo),
        NoticeCode::RedownloadFailed => Some(NoticeView::RedownloadFailed),
        NoticeCode::BookmarkSaved => Some(NoticeView::BookmarkSaved),
        NoticeCode::BookmarkDeleted => Some(NoticeView::BookmarkDeleted),
        // The app sets the folder at each start, so the choice of a folder never comes (a test checks it).
        NoticeCode::FolderChoiceNeeded => None,
        NoticeCode::RadioAddressInvalid => Some(NoticeView::RadioAddressInvalid),
        NoticeCode::RadioInputInvalid => Some(NoticeView::RadioInputInvalid),
        NoticeCode::RadioHomePageInvalid => Some(NoticeView::RadioHomePageInvalid),
        NoticeCode::RadioStationCreated => Some(NoticeView::RadioStationCreated),
        NoticeCode::RadioStationUpdated => Some(NoticeView::RadioStationUpdated),
        NoticeCode::RadioStationDeleted => Some(NoticeView::RadioStationDeleted),
        NoticeCode::NotAvailableInGroup => Some(NoticeView::NotAvailableInGroup),
        NoticeCode::HostControlsGroup => Some(NoticeView::HostControlsGroup),
    }
}

#[cfg(test)]
mod tests {
    use flutterplay_core::{PinError, PinFailure, PinKind};
    use flutterplay_types::ItemKind;

    use super::*;

    fn failure(code: ErrorCode) -> CoreError {
        CoreError::new(code, "http://music.example/rest/x?t=secret")
    }

    #[test]
    fn a_failed_playlist_write_is_a_message_without_the_detail() {
        let update = Update::PlaylistFailed(failure(ErrorCode::Api(ErrorKind::Network)));
        assert_eq!(
            notice_of_update(&update),
            Some(NoticeView::PlaylistFailed {
                reason: FailureReason::Unreachable
            })
        );
        let update = Update::PlaylistFailed(failure(ErrorCode::Api(ErrorKind::Server)));
        assert_eq!(
            notice_of_update(&update),
            Some(NoticeView::PlaylistFailed {
                reason: FailureReason::Refused
            })
        );
    }

    #[test]
    fn a_failed_mark_says_what_the_server_did_not_store() {
        for (change, favourite) in [
            (MarkChange::Star, true),
            (MarkChange::Unstar, true),
            (MarkChange::Rating, false),
        ] {
            let update = Update::MarkFailed(MarkFailure {
                change,
                kind: ItemKind::Song,
                item_id: "s1".to_owned(),
                error: failure(ErrorCode::Offline),
                previous: flutterplay_core::Mark::Rating(0),
            });
            let reason = FailureReason::Unreachable;
            let expected = if favourite {
                NoticeView::FavouriteFailed { reason }
            } else {
                NoticeView::RatingFailed { reason }
            };
            assert_eq!(notice_of_update(&update), Some(expected));
        }
    }

    #[test]
    fn songs_added_to_a_playlist_give_a_message_and_other_events_do_not() {
        let added = Update::PlaylistDone(PlaylistEvent::SongsAdded {
            id: "p1".to_owned(),
            name: "Mix".to_owned(),
            count: 2,
        });
        assert_eq!(
            notice_of_update(&added),
            Some(NoticeView::SongsAdded {
                name: "Mix".to_owned(),
                count: 2
            })
        );
        let renamed = Update::PlaylistDone(PlaylistEvent::Renamed {
            id: "p1".to_owned(),
            name: "Mix".to_owned(),
        });
        assert_eq!(notice_of_update(&renamed), None);
        let smart_updated = Update::PlaylistDone(PlaylistEvent::SmartUpdated {
            id: "sp1".to_owned(),
            name: "Loved".to_owned(),
        });
        assert_eq!(
            notice_of_update(&smart_updated),
            Some(NoticeView::SmartPlaylistUpdated {
                name: "Loved".to_owned(),
            })
        );
        assert_eq!(notice_of_update(&Update::PlayEnded), None);
    }

    #[test]
    fn the_notices_of_the_queue_reach_the_ui_and_the_notices_of_missing_features_do_not() {
        let notice = |code, detail: &str| {
            Update::Notice(Notice {
                code,
                detail: detail.to_owned(),
            })
        };
        assert_eq!(
            notice_of_update(&notice(NoticeCode::SongsSkipped, "3")),
            Some(NoticeView::SongsSkipped { count: 3 })
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::NoSongCanPlay, "")),
            Some(NoticeView::NoSongCanPlay)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::OfflineNotPossible, "")),
            Some(NoticeView::OfflineNotPossible)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::FolderChoiceNeeded, "")),
            None
        );
    }

    #[test]
    fn the_notices_of_play_similar_reach_the_ui() {
        let notice = |code| {
            Update::Notice(Notice {
                code,
                detail: String::new(),
            })
        };
        assert_eq!(
            notice_of_update(&notice(NoticeCode::NoSimilarSongs)),
            Some(NoticeView::NoSimilarSongs)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::SimilarOffline)),
            Some(NoticeView::OfflineNotPossible)
        );
        let failed = Update::SimilarSongsFailed(failure(ErrorCode::Api(ErrorKind::Network)));
        assert_eq!(notice_of_update(&failed), Some(NoticeView::SimilarFailed));
    }

    #[test]
    fn the_notices_of_a_new_download_say_how_many_songs_are_queued() {
        let notice = |code, detail: &str| {
            Update::Notice(Notice {
                code,
                detail: detail.to_owned(),
            })
        };
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RedownloadQueued, "12")),
            Some(NoticeView::RedownloadQueued { count: 12 })
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RedownloadNothingToDo, "")),
            Some(NoticeView::RedownloadNothingToDo)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RedownloadFailed, "")),
            Some(NoticeView::RedownloadFailed)
        );
    }

    #[test]
    fn a_failed_go_online_gives_a_message_without_the_detail() {
        let update = Update::GoOnlineFailed(flutterplay_types::ApiError::new(
            ErrorKind::Network,
            "http://music.example/rest/ping?t=secret",
            0,
        ));
        assert_eq!(notice_of_update(&update), Some(NoticeView::GoOnlineFailed));
    }

    #[test]
    fn a_failed_pin_names_the_item_and_a_repeated_pin_gives_no_message() {
        let failed = |error| {
            Update::PinFailed(PinFailure {
                kind: PinKind::Album,
                item_id: "al1".to_owned(),
                error,
            })
        };
        assert_eq!(
            notice_of_update(&failed(PinError::NotFound)),
            Some(NoticeView::PinFailed {
                kind: PinKindView::Album,
                id: "al1".to_owned(),
                reason: PinFailReason::NotFound,
            })
        );
        assert_eq!(notice_of_update(&failed(PinError::Busy)), None);
    }

    #[test]
    fn bookmark_notices_reach_the_ui() {
        let notice = |code| {
            Update::Notice(Notice {
                code,
                detail: String::new(),
            })
        };
        assert_eq!(
            notice_of_update(&notice(NoticeCode::BookmarkSaved)),
            Some(NoticeView::BookmarkSaved)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::BookmarkDeleted)),
            Some(NoticeView::BookmarkDeleted)
        );
        assert_eq!(
            notice_of_update(&Update::BookmarkFailed(failure(ErrorCode::Offline))),
            Some(NoticeView::BookmarkFailed {
                reason: FailureReason::Unreachable,
            })
        );
        assert_eq!(
            notice_of_update(&Update::BookmarkFailed(failure(ErrorCode::Api(
                ErrorKind::Server
            )))),
            Some(NoticeView::BookmarkFailed {
                reason: FailureReason::Refused,
            })
        );
    }

    #[test]
    fn radio_notices_reach_the_ui() {
        let notice = |code| {
            Update::Notice(Notice {
                code,
                detail: String::new(),
            })
        };
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioStationCreated)),
            Some(NoticeView::RadioStationCreated)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioStationUpdated)),
            Some(NoticeView::RadioStationUpdated)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioStationDeleted)),
            Some(NoticeView::RadioStationDeleted)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioAddressInvalid)),
            Some(NoticeView::RadioAddressInvalid)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioInputInvalid)),
            Some(NoticeView::RadioInputInvalid)
        );
        assert_eq!(
            notice_of_update(&notice(NoticeCode::RadioHomePageInvalid)),
            Some(NoticeView::RadioHomePageInvalid)
        );
        assert_eq!(
            notice_of_update(&Update::RadioStationFailed(failure(ErrorCode::Offline))),
            Some(NoticeView::RadioStationFailed {
                reason: FailureReason::Unreachable,
            })
        );
        assert_eq!(
            notice_of_update(&Update::RadioStationFailed(failure(ErrorCode::Api(
                ErrorKind::Server
            )))),
            Some(NoticeView::RadioStationFailed {
                reason: FailureReason::Refused,
            })
        );
    }
}
