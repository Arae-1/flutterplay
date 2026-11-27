// SPDX-License-Identifier: GPL-3.0-or-later
//! Secret store on the freedesktop Secret Service (`oo7`).
//!
//! The store reads and writes the items that QtKeychain makes for the C++ application.
//! QtKeychain uses the schema `org.qt.keychain`.
//! The attributes are `user` (the key), `server` (the service name), and `type`.
//! The functions in this module that build attributes, labels, and values are pure.
//! So tests can check the item format without a Secret Service.

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use flutterplay_platform::{BoxFuture, SecretError, SecretStore};
use oo7::dbus::{Collection, Service};
use tokio::sync::OnceCell;

/// Name of the schema of QtKeychain. The Secret Service shows it in the attribute `xdg:schema`.
pub const SCHEMA_NAME: &str = "org.qt.keychain";
/// Attribute that holds the name of the schema (set by libsecret).
pub const ATTRIBUTE_SCHEMA: &str = "xdg:schema";
/// Attribute that holds the key (the id of the server profile).
pub const ATTRIBUTE_USER: &str = "user";
/// Attribute that holds the service name of the application.
pub const ATTRIBUTE_SERVER: &str = "server";
/// Attribute that holds the kind of the stored value.
pub const ATTRIBUTE_TYPE: &str = "type";
/// Alias of the collection that QtKeychain uses (`SECRET_COLLECTION_DEFAULT`).
const DEFAULT_ALIAS: &str = "default";

/// The kind of value in an item. QtKeychain writes `Plaintext` for text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// The secret is the UTF-8 text. QtKeychain writes this kind.
    Plaintext,
    /// The secret is the Base64 text of binary data (QtKeychain 0.16 libsecret backend).
    Base64,
    /// The secret is the raw binary data (the KWallet compatibility layer of KDE).
    Binary,
}

impl ValueKind {
    /// The kinds in the order in which a read tries them.
    pub const READ_ORDER: [ValueKind; 3] = [Self::Plaintext, Self::Base64, Self::Binary];

    /// The value of the attribute `type`.
    pub fn attribute_value(self) -> &'static str {
        match self {
            Self::Plaintext => "plaintext",
            Self::Base64 => "base64",
            Self::Binary => "binary",
        }
    }

    /// Make the text of a stored value. Invalid UTF-8 becomes U+FFFD, as `QString::fromUtf8` does.
    pub fn decode(self, stored: &[u8]) -> Result<String, SecretError> {
        match self {
            Self::Plaintext | Self::Binary => Ok(String::from_utf8_lossy(stored).into_owned()),
            Self::Base64 => {
                let raw = STANDARD
                    .decode(stored)
                    .map_err(|_| SecretError::new("the stored value is not valid Base64"))?;
                Ok(String::from_utf8_lossy(&raw).into_owned())
            }
        }
    }
}

/// The attributes that find the item of a key and a kind (`secret_password_lookup`).
pub fn lookup_attributes(service: &str, key: &str, kind: ValueKind) -> HashMap<String, String> {
    HashMap::from([
        (ATTRIBUTE_USER.to_owned(), key.to_owned()),
        (ATTRIBUTE_SERVER.to_owned(), service.to_owned()),
        (ATTRIBUTE_TYPE.to_owned(), kind.attribute_value().to_owned()),
    ])
}

/// The attributes of a new item (`secret_password_store`): the lookup attributes of the kind
/// `Plaintext` and the name of the schema.
pub fn store_attributes(service: &str, key: &str) -> HashMap<String, String> {
    let mut attributes = lookup_attributes(service, key, ValueKind::Plaintext);
    attributes.insert(ATTRIBUTE_SCHEMA.to_owned(), SCHEMA_NAME.to_owned());
    attributes
}

/// The attributes that find the items of a key for a delete (`secret_password_clear`). The kind
/// is not part of them.
pub fn delete_attributes(service: &str, key: &str) -> HashMap<String, String> {
    HashMap::from([
        (ATTRIBUTE_USER.to_owned(), key.to_owned()),
        (ATTRIBUTE_SERVER.to_owned(), service.to_owned()),
    ])
}

/// The label of a new item. It is the label that the KDE wallet shows for items from QtKeychain.
/// The Secret Service does not use the label to find an item.
pub fn item_label(service: &str, key: &str) -> String {
    format!("{service}/{key}")
}

fn failure(error: impl std::fmt::Display) -> SecretError {
    SecretError::new(error.to_string())
}

/// A `SecretStore` on the default collection of the Secret Service.
#[derive(Clone)]
pub struct SecretServiceStore {
    inner: Arc<Inner>,
}

struct Inner {
    service: String,
    connection: OnceCell<zbus::Connection>,
}

impl SecretServiceStore {
    /// Make a store that connects to the session bus on the first call. The service name is the
    /// name that QtKeychain uses as `server` (the C++ application uses `flutterplay`).
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            inner: Arc::new(Inner {
                service: service.into(),
                connection: OnceCell::new(),
            }),
        }
    }

    /// Make a store that uses a connection that the caller made.
    pub fn with_connection(service: impl Into<String>, connection: zbus::Connection) -> Self {
        Self {
            inner: Arc::new(Inner {
                service: service.into(),
                connection: OnceCell::from(connection),
            }),
        }
    }
}

impl Inner {
    async fn connect(&self) -> Result<Service, SecretError> {
        let connection = self
            .connection
            .get_or_try_init(|| async {
                zbus::connection::Builder::session()
                    .method_timeout(std::time::Duration::from_secs(30))
                    .build()
                    .await
                    .map_err(failure)
            })
            .await?;
        // A new session for each call: a restart of the Secret Service cannot break the store.
        Service::new_with_connection(connection)
            .await
            .map_err(failure)
    }

    async fn unlocked(collection: &Collection) -> Result<(), SecretError> {
        if collection.is_locked().await.map_err(failure)? {
            collection.unlock(None).await.map_err(failure)?;
        }
        Ok(())
    }

    async fn read(&self, key: &str) -> Result<Option<String>, SecretError> {
        let service = self.connect().await?;
        let Some(collection) = service.with_alias(DEFAULT_ALIAS).await.map_err(failure)? else {
            return Ok(None);
        };
        Self::unlocked(&collection).await?;
        for kind in ValueKind::READ_ORDER {
            let attributes = lookup_attributes(&self.service, key, kind);
            let items = collection
                .search_items(&attributes)
                .await
                .map_err(failure)?;
            if let Some(item) = items.first() {
                let secret = item.secret().await.map_err(failure)?;
                return kind.decode(secret.as_bytes()).map(Some);
            }
        }
        Ok(None)
    }

    async fn write(&self, key: &str, secret: &str) -> Result<(), SecretError> {
        let service = self.connect().await?;
        let collection = service.default_collection().await.map_err(failure)?;
        Self::unlocked(&collection).await?;
        collection
            .create_item(
                &item_label(&self.service, key),
                &store_attributes(&self.service, key),
                oo7::Secret::text(secret),
                true,
                None,
            )
            .await
            .map_err(failure)?;
        Ok(())
    }

    async fn remove(&self, key: &str) -> Result<(), SecretError> {
        let service = self.connect().await?;
        let Some(collection) = service.with_alias(DEFAULT_ALIAS).await.map_err(failure)? else {
            return Ok(());
        };
        Self::unlocked(&collection).await?;
        let items = collection
            .search_items(&delete_attributes(&self.service, key))
            .await
            .map_err(failure)?;
        for item in items {
            item.delete(None).await.map_err(failure)?;
        }
        Ok(())
    }
}

impl SecretStore for SecretServiceStore {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let (store, key) = (Arc::clone(&self.inner), key.to_owned());
        Box::pin(async move { store.read(&key).await })
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        let (store, key, secret) = (Arc::clone(&self.inner), key.to_owned(), secret.to_owned());
        Box::pin(async move { store.write(&key, &secret).await })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        let (store, key) = (Arc::clone(&self.inner), key.to_owned());
        Box::pin(async move { store.remove(&key).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_attributes_match_libsecret_lookup() {
        let attributes = lookup_attributes("svc", "id-1", ValueKind::Plaintext);
        assert_eq!(attributes.len(), 3);
        assert_eq!(attributes["user"], "id-1");
        assert_eq!(attributes["server"], "svc");
        assert_eq!(attributes["type"], "plaintext");
    }

    #[test]
    fn store_attributes_add_the_schema() {
        let attributes = store_attributes("svc", "id-1");
        assert_eq!(attributes.len(), 4);
        assert_eq!(attributes["xdg:schema"], "org.qt.keychain");
        assert_eq!(attributes["type"], "plaintext");
    }

    #[test]
    fn delete_attributes_have_no_type() {
        let attributes = delete_attributes("svc", "id-1");
        assert_eq!(attributes.len(), 2);
        assert!(!attributes.contains_key("type"));
    }

    #[test]
    fn label_is_service_and_key() {
        assert_eq!(item_label("svc", "id-1"), "svc/id-1");
    }

    #[test]
    fn value_codec() {
        let text = "pässwörd \u{1F512}";
        assert_eq!(ValueKind::Plaintext.decode(text.as_bytes()).unwrap(), text);
        assert_eq!(ValueKind::Binary.decode(text.as_bytes()).unwrap(), text);
        let encoded = STANDARD.encode(text);
        assert_eq!(ValueKind::Base64.decode(encoded.as_bytes()).unwrap(), text);
        assert!(ValueKind::Base64.decode(b"%%%").is_err());
        assert_eq!(
            ValueKind::Plaintext.decode(b"a\xffb").unwrap(),
            "a\u{FFFD}b"
        );
        assert_eq!(ValueKind::Plaintext.decode(b"").unwrap(), "");
    }
}
