// SPDX-License-Identifier: GPL-3.0-or-later
//! Client for the Navidrome native API (a react-admin style REST API).
//!
//! The client logs in with the user name and the password, and it keeps the JWT.
//! It logs in again once when the server refuses the token.
//! Do not start two calls at the same time.
//! A call sends its request when the call is made (see [`SubsonicClient`](crate::SubsonicClient)).
//! The later steps of a call run while the caller polls the future. Examples are the list after the login.

use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};

use flutterplay_types::{ApiError, ApiResult, ErrorKind, ServerProfile, network_code};
use serde_json::{Value, json};
use url::Url;

use crate::query::Query;
use crate::transport::{
    ApiTransport, BoxFuture, Gate, HttpRequest, HttpResponse, Method, append_path,
};

/// The header carries the JWT with the prefix "Bearer " in a request.
/// An answer carries the refreshed JWT without the prefix. The names of headers have no case.
const AUTHORIZATION_HEADER: &str = "X-ND-Authorization";
const BEARER_PREFIX: &str = "Bearer ";
const TOTAL_COUNT_HEADER: &str = "X-Total-Count";

/// A page of a list from the Navidrome native API.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NativePage {
    pub items: Vec<Value>,
    /// From the X-Total-Count header. -1 when the header is missing.
    pub total_count: i32,
}

/// A request for a list resource of the Navidrome native API.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NativeListRequest {
    /// For example "song". The request goes to "/api/<resource>".
    pub resource: String,
    /// Index of the first item.
    pub start: i32,
    /// Index after the last item. The page holds `end - start` items.
    pub end: i32,
    /// Sort field. Empty for the default order of the server.
    pub sort: String,
    pub descending: bool,
    /// Filter fields as query parameters.
    pub filters: Vec<(String, String)>,
}

struct Inner {
    profile: ServerProfile,
    password: String,
    transport: Arc<ApiTransport>,
    token: Mutex<String>,
}

impl Inner {
    fn token(&self) -> String {
        self.token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_token(&self, token: String) {
        *self
            .token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = token;
    }

    fn base_url(&self) -> ApiResult<Url> {
        Url::parse(&self.profile.base_url).map_err(|_| {
            ApiError::new(
                ErrorKind::Network,
                "The address of the server is not valid.",
                network_code::PROTOCOL_UNKNOWN,
            )
        })
    }

    /// Send the login request now.
    fn login(self: &Arc<Self>) -> BoxFuture<ApiResult<String>> {
        let body = json!({"username": self.profile.user_name, "password": self.password})
            .to_string()
            .into_bytes();
        let pending = self.base_url().map(|base| {
            self.transport.fetch_api(
                HttpRequest::post_json(append_path(&base, "auth/login"), body, None),
                Gate::Respect,
            )
        });
        let inner = Arc::clone(self);
        Box::pin(async move {
            let answer = match pending {
                Ok(pending) => pending.await,
                Err(error) => Err(error),
            };
            let answer = match answer {
                Ok(response) => response,
                Err(error) => {
                    inner.set_token(String::new());
                    return Err(error);
                }
            };
            let token = serde_json::from_slice::<Value>(&answer.body)
                .ok()
                .and_then(|document| {
                    document
                        .get("token")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            if token.is_empty() {
                inner.set_token(String::new());
                return Err(ApiError::new(
                    ErrorKind::Parse,
                    "The login answer has no token.",
                    0,
                ));
            }
            inner.set_token(token.clone());
            Ok(token)
        })
    }

    fn list_url(&self, request: &NativeListRequest) -> ApiResult<Url> {
        let mut query = Query::new();
        query.add("_start", request.start.to_string());
        query.add("_end", request.end.to_string());
        if !request.sort.is_empty() {
            query.add("_sort", request.sort.as_str());
            query.add("_order", if request.descending { "DESC" } else { "ASC" });
        }
        for (key, value) in &request.filters {
            query.add(key.as_str(), value.as_str());
        }
        let mut url = append_path(&self.base_url()?, &format!("api/{}", request.resource));
        url.set_query(Some(&query.encoded()));
        Ok(url)
    }

    /// Build a URL for a relative API path (for example `"api/playlist"`).
    fn api_url(&self, path: &str) -> ApiResult<Url> {
        let base = self.base_url()?;
        Ok(append_path(&base, path.trim_start_matches('/')))
    }

    /// Build an HTTP request with the current bearer token attached.
    fn build_request(&self, method: Method, url: Url, body: Option<Vec<u8>>) -> HttpRequest {
        let request = match method {
            Method::Get => HttpRequest::get(url, None),
            Method::Post => HttpRequest::post_json(url, body.unwrap_or_default(), None),
            Method::Put => HttpRequest::put_json(url, body.unwrap_or_default(), None),
            Method::Delete => HttpRequest::delete(url, None),
        };
        request.with_header(
            AUTHORIZATION_HEADER,
            format!("{BEARER_PREFIX}{}", self.token()),
        )
    }

    /// Send an authorized request now, with the token that the client holds.
    fn send_authorized(
        &self,
        method: Method,
        url: &ApiResult<Url>,
        body: Option<&[u8]>,
    ) -> BoxFuture<ApiResult<HttpResponse>> {
        match url {
            Ok(url) => {
                let request = self.build_request(method, url.clone(), body.map(|b| b.to_vec()));
                Box::pin(self.transport.fetch_api(request, Gate::Respect))
            }
            Err(error) => {
                let error = error.clone();
                Box::pin(async move { Err(error) })
            }
        }
    }

    /// Apply passive token refresh from an answer header.
    fn refresh_token(&self, response: &HttpResponse) {
        if let Some(refreshed) = response
            .header(AUTHORIZATION_HEADER)
            .filter(|value| !value.is_empty())
        {
            let token = refreshed.strip_prefix(BEARER_PREFIX).unwrap_or(refreshed);
            self.set_token(token.trim().to_owned());
        }
    }

    /// Read the answer of an authorized request. When the server refuses the token and `may_login_again` is true, log in once and ask again.
    async fn finish_authorized(
        self: Arc<Self>,
        method: Method,
        url: ApiResult<Url>,
        body: Option<Vec<u8>>,
        mut may_login_again: bool,
        mut pending: BoxFuture<ApiResult<HttpResponse>>,
    ) -> ApiResult<HttpResponse> {
        let response = loop {
            match pending.await {
                Err(error) if error.kind == ErrorKind::Auth && may_login_again => {
                    self.set_token(String::new());
                    self.login().await?;
                    pending = self.send_authorized(method, &url, body.as_deref());
                    may_login_again = false;
                }
                Err(error) => return Err(error),
                Ok(response) => break response,
            }
        };
        self.refresh_token(&response);
        Ok(response)
    }

    /// Execute an authorized request, logging in first if there is no token and re-logging in once on 401.
    fn execute_authorized(
        self: &Arc<Self>,
        method: Method,
        url: ApiResult<Url>,
        body: Option<Vec<u8>>,
    ) -> impl Future<Output = ApiResult<HttpResponse>> + Send + use<> {
        let inner = Arc::clone(self);
        // The first request goes out now. The login comes first when the client holds no token.
        let first: BoxFuture<ApiResult<Option<BoxFuture<ApiResult<HttpResponse>>>>> =
            if !self.token().is_empty() {
                let pending = inner.send_authorized(method, &url, body.as_deref());
                Box::pin(async move { Ok(Some(pending)) })
            } else {
                let login = inner.login();
                Box::pin(async move { login.await.map(|_| None) })
            };
        async move {
            match first.await? {
                Some(pending) => {
                    inner
                        .finish_authorized(method, url, body, true, pending)
                        .await
                }
                None => {
                    let pending = inner.send_authorized(method, &url, body.as_deref());
                    inner
                        .finish_authorized(method, url, body, false, pending)
                        .await
                }
            }
        }
    }
}

fn parse_json_value(response: &HttpResponse) -> ApiResult<Value> {
    serde_json::from_slice::<Value>(&response.body).map_err(|error| {
        ApiError::new(
            ErrorKind::Parse,
            format!("The answer is not valid JSON ({error})."),
            0,
        )
    })
}

/// Client for the Navidrome native API.
pub struct NativeClient {
    inner: Arc<Inner>,
}

impl fmt::Debug for NativeClient {
    // The password and the token stay out of the text.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeClient")
            .field("profile", &self.inner.profile)
            .finish_non_exhaustive()
    }
}

impl NativeClient {
    pub fn new(
        profile: ServerProfile,
        password: impl Into<String>,
        transport: Arc<ApiTransport>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                profile,
                password: password.into(),
                transport,
                token: Mutex::new(String::new()),
            }),
        }
    }

    pub fn profile(&self) -> &ServerProfile {
        &self.inner.profile
    }

    /// True when the client holds a token.
    pub fn is_logged_in(&self) -> bool {
        !self.inner.token().is_empty()
    }

    /// The URL of a list request.
    pub fn list_url(&self, request: &NativeListRequest) -> ApiResult<Url> {
        self.inner.list_url(request)
    }

    /// Log in with POST /auth/login. The result is the token.
    pub fn login(&self) -> impl Future<Output = ApiResult<String>> + Send + use<> {
        self.inner.login()
    }

    /// Read one page of a list. Log in first when there is no token.
    pub fn list(
        &self,
        request: &NativeListRequest,
    ) -> impl Future<Output = ApiResult<NativePage>> + Send + use<> {
        let url = self.inner.list_url(request);
        let call = self.inner.execute_authorized(Method::Get, url, None);
        async move {
            let response = call.await?;
            let items = match serde_json::from_slice::<Value>(&response.body) {
                Ok(Value::Array(items)) => items,
                Ok(_) => {
                    return Err(ApiError::new(
                        ErrorKind::Parse,
                        "The answer is not a JSON array (no error occurred).",
                        0,
                    ));
                }
                Err(error) => {
                    return Err(ApiError::new(
                        ErrorKind::Parse,
                        format!("The answer is not a JSON array ({error})."),
                        0,
                    ));
                }
            };
            let total_count = response
                .header(TOTAL_COUNT_HEADER)
                .and_then(|value| value.trim().parse::<i32>().ok())
                .unwrap_or(-1);
            Ok(NativePage { items, total_count })
        }
    }

    /// Send an authorized `GET` request and parse the JSON response.
    pub fn get_json(&self, path: &str) -> impl Future<Output = ApiResult<Value>> + Send + use<> {
        let url = self.inner.api_url(path);
        let call = self.inner.execute_authorized(Method::Get, url, None);
        async move {
            let response = call.await?;
            parse_json_value(&response)
        }
    }

    /// Send an authorized `POST` request with a JSON body and parse the JSON response.
    pub fn post_json(
        &self,
        path: &str,
        body: &Value,
    ) -> impl Future<Output = ApiResult<Value>> + Send + use<> {
        let url = self.inner.api_url(path);
        let encoded = serde_json::to_vec(body).unwrap_or_default();
        let call = self
            .inner
            .execute_authorized(Method::Post, url, Some(encoded));
        async move {
            let response = call.await?;
            parse_json_value(&response)
        }
    }

    /// Send an authorized `PUT` request with a JSON body and parse the JSON response.
    pub fn put_json(
        &self,
        path: &str,
        body: &Value,
    ) -> impl Future<Output = ApiResult<Value>> + Send + use<> {
        let url = self.inner.api_url(path);
        let encoded = serde_json::to_vec(body).unwrap_or_default();
        let call = self
            .inner
            .execute_authorized(Method::Put, url, Some(encoded));
        async move {
            let response = call.await?;
            parse_json_value(&response)
        }
    }

    /// Send an authorized `DELETE` request.
    pub fn delete(&self, path: &str) -> impl Future<Output = ApiResult<()>> + Send + use<> {
        let url = self.inner.api_url(path);
        let call = self.inner.execute_authorized(Method::Delete, url, None);
        async move {
            call.await?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::HttpTransport;

    struct DummyTransport;

    impl HttpTransport for DummyTransport {
        fn send(
            &self,
            _request: HttpRequest,
        ) -> BoxFuture<Result<HttpResponse, crate::transport::TransportError>> {
            Box::pin(async {
                Err(crate::transport::TransportError::network(
                    "unused",
                    network_code::UNKNOWN,
                ))
            })
        }
    }

    #[test]
    fn list_url_rejects_invalid_base_url_and_debug_omits_password() {
        let transport = ApiTransport::new(Arc::new(DummyTransport));
        let client = NativeClient::new(
            ServerProfile::new("not a url", "ann"),
            "secret-pw",
            transport,
        );
        let debug = format!("{client:?}");
        assert!(!debug.contains("secret-pw"), "{debug}");
        let error = client.list_url(&NativeListRequest::default()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Network);
        assert_eq!(error.code, network_code::PROTOCOL_UNKNOWN);
    }
}
