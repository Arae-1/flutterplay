// SPDX-License-Identifier: GPL-3.0-or-later
//! The secret store of the core. Kotlin implements it with the Android Keystore (`KeystoreSecretStore`).
//! The core calls it through the `SecretStore` trait of `flutterplay_platform`. This module joins the two.

use std::sync::Arc;

use flutterplay_platform::{BoxFuture, SecretError, SecretStore};

/// Why the secret store failed. Kotlin throws this error from its methods.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum SecretFailure {
    // The field has no name `message`: the Kotlin bindings would declare a second `message` in an exception.
    #[error("{reason}")]
    Failed { reason: String },
}

/// An error in the bridge itself (a panic or a wrong type in the Kotlin code) is a failure of the store.
impl From<uniffi::UnexpectedUniFFICallbackError> for SecretFailure {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed {
            reason: error.to_string(),
        }
    }
}

impl From<SecretFailure> for SecretError {
    fn from(failure: SecretFailure) -> Self {
        let SecretFailure::Failed { reason } = failure;
        Self::new(reason)
    }
}

/// The store that Kotlin implements. A value is the password of a profile. The key is the identifier of the profile.
#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ForeignSecretStore: Send + Sync {
    /// The saved secret, or `None` when the key has no secret.
    async fn get(&self, key: String) -> Result<Option<String>, SecretFailure>;
    async fn put(&self, key: String, secret: String) -> Result<(), SecretFailure>;
    async fn delete(&self, key: String) -> Result<(), SecretFailure>;
}

/// Gives the store of Kotlin to the core.
pub(crate) struct SecretBridge(pub Arc<dyn ForeignSecretStore>);

impl SecretStore for SecretBridge {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let (store, key) = (Arc::clone(&self.0), key.to_owned());
        Box::pin(async move { Ok(store.get(key).await?) })
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        let (store, key, secret) = (Arc::clone(&self.0), key.to_owned(), secret.to_owned());
        Box::pin(async move { Ok(store.put(key, secret).await?) })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        let (store, key) = (Arc::clone(&self.0), key.to_owned());
        Box::pin(async move { Ok(store.delete(key).await?) })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct MemoryStore(Mutex<HashMap<String, String>>);

    #[async_trait::async_trait]
    impl ForeignSecretStore for MemoryStore {
        async fn get(&self, key: String) -> Result<Option<String>, SecretFailure> {
            Ok(self.0.lock().expect("lock").get(&key).cloned())
        }
        async fn put(&self, key: String, secret: String) -> Result<(), SecretFailure> {
            if secret.is_empty() {
                return Err(SecretFailure::Failed {
                    reason: "empty".to_owned(),
                });
            }
            self.0.lock().expect("lock").insert(key, secret);
            Ok(())
        }
        async fn delete(&self, key: String) -> Result<(), SecretFailure> {
            self.0.lock().expect("lock").remove(&key);
            Ok(())
        }
    }

    #[test]
    fn the_bridge_passes_the_secret_and_the_failure_to_the_core() {
        let runtime = tokio_runtime();
        let bridge = SecretBridge(Arc::new(MemoryStore::default()));
        runtime.block_on(async {
            assert_eq!(bridge.get("profile").await.expect("get"), None);
            bridge.put("profile", "secret").await.expect("put");
            assert_eq!(
                bridge.get("profile").await.expect("get"),
                Some("secret".to_owned())
            );
            let failure = bridge.put("profile", "").await.expect_err("a failure");
            assert_eq!(failure.message, "empty");
            bridge.delete("profile").await.expect("delete");
            assert_eq!(bridge.get("profile").await.expect("get"), None);
        });
    }

    fn tokio_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
    }
}
