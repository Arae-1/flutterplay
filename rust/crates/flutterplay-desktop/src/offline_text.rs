//! The Rust functions that pick the text of an offline reason. The rules are in `flutterplay_desktop_logic::offline_text`.
//!
//! The C++ side gives the number of its enum value (the order of the C++ enums is the order of the Rust enums: `OfflineError::Code`,
//! `PinError`, `StorageMoveError`, `StopReason`, and `RootProblem`). The result is the number of the text, or 0 for no text. The
//! shim `src/ui/shim/offlinetexts.cpp` translates the number (`Flutterplay::Shim::offlineText`).

use flutterplay_desktop_logic::offline_text::{self, OfflineText};
use flutterplay_offline::{OfflineErrorCode, PinError, RootProblem, StopReason, StorageMoveError};

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Flutterplay::OfflineRules"]
    extern "Rust" {
        /// The number of the text of a file error. `code` is the number of `Flutterplay::OfflineError::Code`. 0 for no text.
        fn file_error_text(code: u8, status: i32) -> u8;
        /// The number of the text of a pin error. `error` is the number of `Flutterplay::PinError`. 0 for no text.
        fn pin_error_text(error: u8) -> u8;
        /// The number of the text of a move error. `error` is the number of `Flutterplay::StorageMoveError`. 0 for no text.
        fn move_error_text(error: u8) -> u8;
        /// The number of the text of a stop reason. `reason` is the number of `Flutterplay::OfflineDownloader::StopReason`. 0 for no text.
        fn stop_reason_text(reason: u8) -> u8;
        /// The number of the text of a folder that cannot be used. `problem` is the number of `Flutterplay::OfflineStorage::RootProblem`.
        fn folder_problem_text(problem: u8) -> u8;
    }
}

/// The number of a text, or 0 for no text.
fn number(text: Option<OfflineText>) -> u8 {
    text.map_or(0, |text| text as u8)
}

/// The enum value of the given number. None for a number that is out of range.
fn from_number<T: Copy>(values: &[T], n: u8) -> Option<T> {
    values.get(usize::from(n)).copied()
}

fn file_error_text(code: u8, status: i32) -> u8 {
    const CODES: [OfflineErrorCode; 13] = [
        OfflineErrorCode::None,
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
    ];
    from_number(&CODES, code).map_or(0, |code| number(offline_text::file_error(code, status)))
}

fn pin_error_text(error: u8) -> u8 {
    const ERRORS: [PinError; 7] = [
        PinError::None,
        PinError::NoServer,
        PinError::Busy,
        PinError::Unreachable,
        PinError::NotFound,
        PinError::ServerError,
        PinError::Database,
    ];
    from_number(&ERRORS, error).map_or(0, |error| number(offline_text::pin_error(error)))
}

fn move_error_text(error: u8) -> u8 {
    const ERRORS: [StorageMoveError; 7] = [
        StorageMoveError::None,
        StorageMoveError::NotAbsolute,
        StorageMoveError::SameFolder,
        StorageMoveError::Nested,
        StorageMoveError::NotUsable,
        StorageMoveError::CopyFailed,
        StorageMoveError::OldNotRemoved,
    ];
    from_number(&ERRORS, error).map_or(0, |error| number(offline_text::move_error(error)))
}

fn stop_reason_text(reason: u8) -> u8 {
    const REASONS: [StopReason; 8] = [
        StopReason::None,
        StopReason::NoServer,
        StopReason::NoStorage,
        StopReason::Moving,
        StopReason::NotAllowed,
        StopReason::UserPaused,
        StopReason::DiskFull,
        StopReason::WriteError,
    ];
    from_number(&REASONS, reason).map_or(0, |reason| number(offline_text::stop_reason(reason)))
}

fn folder_problem_text(problem: u8) -> u8 {
    const PROBLEMS: [RootProblem; 5] = [
        RootProblem::None,
        RootProblem::NotAbsolute,
        RootProblem::NotADirectory,
        RootProblem::CannotCreate,
        RootProblem::NotWritable,
    ];
    from_number(&PROBLEMS, problem)
        .map_or(0, |problem| number(offline_text::folder_problem(problem)))
}
