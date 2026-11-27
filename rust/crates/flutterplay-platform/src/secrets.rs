// SPDX-License-Identifier: GPL-3.0-or-later
//! Asynchronous credential storage trait and error type.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

/// Heap-allocated future returned by asynchronous platform traits.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// Error returned when a secret store operation fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretError {
    pub message: String,
}

impl SecretError {
    /// Create a secret store error with the given message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SecretError {}

/// Asynchronous storage for profile passwords and tokens.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>>;
    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>>;
    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>>;
}
