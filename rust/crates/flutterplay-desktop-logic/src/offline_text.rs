//! The texts of the offline cache: which text a reason gives.
//!
//! This module picks the text. The words are in the shim (`src/ui/shim/offlinetexts.cpp`), which translates each number of
//! [`OfflineText`]. The numbers are the ids of the shim, so a new text adds a number here and a case there.
//!
//! The texts are the same as the C++ functions of `src/ui/glue/offlineerrortext.cpp` and of the controller.

use flutterplay_offline::{OfflineErrorCode, PinError, RootProblem, StopReason, StorageMoveError};

/// A text of the offline cache. The discriminant is the number of the text in the shim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OfflineText {
    FileDiskFull = 1,
    FileWriteError = 2,
    /// "The server answered with the error %1." The number of the text is the HTTP status.
    FileHttpStatus = 3,
    FileHttpError = 4,
    FileServerError = 5,
    FileRefusedBody = 6,
    FileTooSmall = 7,
    FileNetwork = 8,
    FileTruncated = 9,
    FileCancelled = 10,
    FileNotInLibrary = 11,
    FileDatabase = 12,
    FileUnknown = 13,
    PinNoServer = 14,
    PinUnreachable = 15,
    PinNotFound = 16,
    PinServerError = 17,
    PinDatabase = 18,
    /// "The folder is not valid." It is the text of a move and of a folder that is not absolute.
    FolderNotAbsolute = 19,
    MoveSameFolder = 20,
    MoveNested = 21,
    MoveNotUsable = 22,
    MoveCopyFailed = 23,
    MoveOldNotRemoved = 24,
    StopNoStorage = 25,
    StopDiskFull = 26,
    StopWriteError = 27,
    FolderNotADirectory = 28,
    FolderCannotCreate = 29,
    FolderNotWritable = 30,
}

/// The text of a file that could not be downloaded. `status` is the HTTP status, 0 when there is none. None for no error.
pub fn file_error(code: OfflineErrorCode, status: i32) -> Option<OfflineText> {
    use OfflineErrorCode as Code;
    Some(match code {
        Code::None => return None,
        Code::DiskFull => OfflineText::FileDiskFull,
        Code::WriteError => OfflineText::FileWriteError,
        Code::HttpError if status > 0 => OfflineText::FileHttpStatus,
        Code::HttpError => OfflineText::FileHttpError,
        Code::ServerError => OfflineText::FileServerError,
        Code::RefusedBody => OfflineText::FileRefusedBody,
        Code::TooSmall => OfflineText::FileTooSmall,
        Code::Network => OfflineText::FileNetwork,
        Code::Truncated => OfflineText::FileTruncated,
        Code::Cancelled => OfflineText::FileCancelled,
        Code::NotInLibrary => OfflineText::FileNotInLibrary,
        Code::Database => OfflineText::FileDatabase,
        Code::Unknown => OfflineText::FileUnknown,
    })
}

/// The text of a pin that failed. None for a pin that is stored and for a busy pin: they need no message.
pub fn pin_error(error: PinError) -> Option<OfflineText> {
    Some(match error {
        // The desktop app sets no download limit, so it never gets `OverLimit`.
        PinError::None | PinError::Busy | PinError::OverLimit => return None,
        PinError::NoServer => OfflineText::PinNoServer,
        PinError::Unreachable => OfflineText::PinUnreachable,
        PinError::NotFound => OfflineText::PinNotFound,
        PinError::ServerError => OfflineText::PinServerError,
        PinError::Database => OfflineText::PinDatabase,
    })
}

/// The text of a move of the offline files that failed or ended with a warning. None for a clean move.
pub fn move_error(error: StorageMoveError) -> Option<OfflineText> {
    Some(match error {
        StorageMoveError::None => return None,
        StorageMoveError::NotAbsolute => OfflineText::FolderNotAbsolute,
        StorageMoveError::SameFolder => OfflineText::MoveSameFolder,
        StorageMoveError::Nested => OfflineText::MoveNested,
        StorageMoveError::NotUsable => OfflineText::MoveNotUsable,
        StorageMoveError::CopyFailed => OfflineText::MoveCopyFailed,
        StorageMoveError::OldNotRemoved => OfflineText::MoveOldNotRemoved,
    })
}

/// The text of a stop reason that needs the user. Only the folder, the disk, and the write reasons have a text.
pub fn stop_reason(reason: StopReason) -> Option<OfflineText> {
    match reason {
        StopReason::NoStorage => Some(OfflineText::StopNoStorage),
        StopReason::DiskFull => Some(OfflineText::StopDiskFull),
        StopReason::WriteError => Some(OfflineText::StopWriteError),
        StopReason::None
        | StopReason::NoServer
        | StopReason::Moving
        | StopReason::NotAllowed
        | StopReason::UserPaused
        // The desktop app never sends `SetDownloadNetworkAllowed`.
        | StopReason::Metered => None,
    }
}

/// The text of a folder that cannot be used. None when it can be used.
pub fn folder_problem(problem: RootProblem) -> Option<OfflineText> {
    match problem {
        RootProblem::None => None,
        RootProblem::NotAbsolute => Some(OfflineText::FolderNotAbsolute),
        RootProblem::NotADirectory => Some(OfflineText::FolderNotADirectory),
        RootProblem::CannotCreate => Some(OfflineText::FolderCannotCreate),
        RootProblem::NotWritable => Some(OfflineText::FolderNotWritable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_error_gives_no_text() {
        assert_eq!(file_error(OfflineErrorCode::None, 0), None);
    }

    #[test]
    fn every_file_code_gives_a_text_except_none() {
        for code in [
            OfflineErrorCode::Unknown,
            OfflineErrorCode::DiskFull,
            OfflineErrorCode::WriteError,
            OfflineErrorCode::HttpError,
            OfflineErrorCode::ServerError,
            OfflineErrorCode::RefusedBody,
            OfflineErrorCode::TooSmall,
            OfflineErrorCode::Network,
            OfflineErrorCode::Truncated,
            OfflineErrorCode::Cancelled,
            OfflineErrorCode::NotInLibrary,
            OfflineErrorCode::Database,
        ] {
            assert!(file_error(code, 503).is_some(), "{code:?}");
        }
    }

    #[test]
    fn an_http_error_with_a_status_has_the_status_text() {
        assert_eq!(
            file_error(OfflineErrorCode::HttpError, 503),
            Some(OfflineText::FileHttpStatus)
        );
        assert_eq!(
            file_error(OfflineErrorCode::HttpError, 0),
            Some(OfflineText::FileHttpError)
        );
    }

    #[test]
    fn no_pin_error_and_no_busy_gives_no_text() {
        assert_eq!(pin_error(PinError::None), None);
        assert_eq!(pin_error(PinError::Busy), None);
    }

    #[test]
    fn every_pin_error_gives_a_text() {
        for error in [
            PinError::NoServer,
            PinError::Unreachable,
            PinError::NotFound,
            PinError::ServerError,
            PinError::Database,
        ] {
            assert!(pin_error(error).is_some(), "{error:?}");
        }
    }

    #[test]
    fn every_move_error_gives_a_text_except_none() {
        assert_eq!(move_error(StorageMoveError::None), None);
        for error in [
            StorageMoveError::NotAbsolute,
            StorageMoveError::SameFolder,
            StorageMoveError::Nested,
            StorageMoveError::NotUsable,
            StorageMoveError::CopyFailed,
            StorageMoveError::OldNotRemoved,
        ] {
            assert!(move_error(error).is_some(), "{error:?}");
        }
    }

    #[test]
    fn only_the_stop_reasons_that_need_the_user_give_a_text() {
        for reason in [
            StopReason::None,
            StopReason::NoServer,
            StopReason::Moving,
            StopReason::NotAllowed,
            StopReason::UserPaused,
        ] {
            assert_eq!(stop_reason(reason), None, "{reason:?}");
        }
        for reason in [
            StopReason::NoStorage,
            StopReason::DiskFull,
            StopReason::WriteError,
        ] {
            assert!(stop_reason(reason).is_some(), "{reason:?}");
        }
    }

    #[test]
    fn a_usable_folder_has_no_text() {
        assert_eq!(folder_problem(RootProblem::None), None);
        assert_eq!(
            folder_problem(RootProblem::NotWritable),
            Some(OfflineText::FolderNotWritable)
        );
    }
}
