// SPDX-License-Identifier: GPL-3.0-or-later
//! Authentication, CORS headers, and JSON HTTP response helpers.

use bytes::Bytes;
use http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    AUTHORIZATION, CONTENT_TYPE,
};
use http::{HeaderMap, HeaderValue, Response, StatusCode, Uri};
use serde::Serialize;

/// Compare two byte slices in constant time with respect to their contents.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Extract the bearer token from `Authorization: Bearer <token>` or the `token` query parameter.
pub fn extract_token(headers: &HeaderMap, uri: &Uri) -> Option<String> {
    if let Some(auth_header) = headers.get(AUTHORIZATION)
        && let Ok(auth_str) = auth_header.to_str()
    {
        let trimmed = auth_str.trim();
        if let Some(rest) = trimmed
            .strip_prefix("Bearer ")
            .or_else(|| trimmed.strip_prefix("bearer "))
        {
            return Some(rest.trim().to_owned());
        }
    }

    if let Some(query) = uri.query() {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if key == "token" {
                return Some(value.into_owned());
            }
        }
    }

    None
}

/// Return `true` when `expected_token` is empty or matches the request's bearer/query token.
pub fn is_authorized(expected_token: &str, headers: &HeaderMap, uri: &Uri) -> bool {
    if expected_token.is_empty() {
        return true;
    }
    let Some(provided) = extract_token(headers, uri) else {
        return false;
    };
    constant_time_eq(expected_token.as_bytes(), provided.as_bytes())
}

/// Add permissive CORS headers when `cors_enabled` is `true`.
pub fn apply_cors_headers(response: &mut Response<Bytes>, cors_enabled: bool) {
    if !cors_enabled {
        return;
    }
    let headers = response.headers_mut();
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, Content-Type"),
    );
}

/// Build an empty `204 No Content` response (used for CORS preflight `OPTIONS`).
pub fn no_content_response() -> Response<Bytes> {
    let mut response = Response::new(Bytes::new());
    *response.status_mut() = StatusCode::NO_CONTENT;
    response
}

/// Serialize `payload` as a JSON HTTP response with `status`.
pub fn json_response<T: Serialize>(status: StatusCode, payload: &T) -> Response<Bytes> {
    let body = serde_json::to_vec(payload).unwrap_or_else(|_| b"{}".to_vec());
    let mut response = Response::new(Bytes::from(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
}

/// Build a JSON error response `{ "error": message }`.
pub fn json_error(status: StatusCode, message: impl Into<String>) -> Response<Bytes> {
    #[derive(Serialize)]
    struct ErrorBody {
        error: String,
    }
    json_response(
        status,
        &ErrorBody {
            error: message.into(),
        },
    )
}

/// Build a `401 Unauthorized` JSON response.
pub fn unauthorized_response() -> Response<Bytes> {
    json_error(StatusCode::UNAUTHORIZED, "unauthorized")
}
