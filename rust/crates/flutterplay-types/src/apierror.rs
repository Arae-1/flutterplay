// SPDX-License-Identifier: GPL-3.0-or-later
//! The reason that an API call failed, and the result type of an API call.

use std::fmt;

/// The numbers that `ApiError::code` holds for the kind `Network`. They are the numbers of `QNetworkReply::NetworkError`
/// in the C++ code, so a stored or logged code keeps its meaning.
pub mod network_code {
    /// The server refused the connection.
    pub const CONNECTION_REFUSED: i32 = 1;
    /// The server closed the connection before the answer was complete.
    pub const REMOTE_HOST_CLOSED: i32 = 2;
    /// The host name cannot be found.
    pub const HOST_NOT_FOUND: i32 = 3;
    /// The transfer made no progress for the time-out.
    pub const TIMEOUT: i32 = 4;
    /// The application stopped the request itself. This is not a failure of the connection.
    pub const OPERATION_CANCELED: i32 = 5;
    /// The server sent more redirects than the limit.
    pub const TOO_MANY_REDIRECTS: i32 = 10;
    /// A redirect from https to http. The transport does not follow it.
    pub const INSECURE_REDIRECT: i32 = 11;
    /// A redirect from an http address to another http origin that the user did not confirm. The transport does not follow it.
    pub const UNCONFIRMED_REDIRECT: i32 = 12;
    /// Another failure of the network.
    pub const UNKNOWN: i32 = 99;
    /// The scheme of the address is not known (or the address is not valid).
    pub const PROTOCOL_UNKNOWN: i32 = 301;
}

/// The kind of an API error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// No connection, a time-out, or a refused connection.
    Network,
    /// The certificate of the server is not valid. The detail is the first reason of the TLS layer.
    Certificate,
    /// The address uses https, but the port does not speak TLS.
    NotTls,
    /// The TLS handshake failed for another reason. The detail is the text of the TLS layer.
    TlsFailed,
    /// The address uses http, but the port speaks TLS.
    NeedsTls,
    /// The server answered with an unexpected HTTP status.
    Http,
    /// The server refused the user name or the password.
    Auth,
    /// The server answered with an API error.
    Server,
    /// The answer is not in the expected format.
    Parse,
    /// The local cache failed.
    Storage,
    /// The application is in offline mode. The transport did not send the request.
    Offline,
}

/// The error of an API call. The detail never holds a secret: the transport and the parsers redact it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub kind: ErrorKind,
    /// The text of the error in English, as the server or the network layer gives it. The user interface adds its own text.
    pub detail: String,
    /// The HTTP status or the API error code, or for the kind `Network` the number of `network_code`. Zero when not applicable.
    pub code: i32,
}

impl ApiError {
    pub fn new(kind: ErrorKind, detail: impl Into<String>, code: i32) -> Self {
        Self {
            kind,
            detail: detail.into(),
            code,
        }
    }

    /// True when the request did not reach the server because of the connection.
    /// Examples are no route, a refused connection, a lost connection, or a time-out.
    /// An answer of the server is never a connection failure.
    /// An HTTP error status is not a connection failure either. The same holds for an API error.
    /// A request that the application stopped or did not send (Offline) is not a connection failure either.
    /// The offline mode counts these failures.
    pub fn is_connection_failure(&self) -> bool {
        self.kind == ErrorKind::Network && self.code != network_code::OPERATION_CANCELED
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for ApiError {}

/// The result of an API call: a value or an error. A call that returns no data has the value `()`.
pub type ApiResult<T> = Result<T, ApiError>;
