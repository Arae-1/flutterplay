//! The platform for the C++ tests of the Rust objects (`tst_backend_rs`). The product does not use it, and it never touches the desktop
//! wallet or the real directories: the test gives the directories, and the wallet is in memory.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use araeplay_core::{CoreConfig, PageRequest, Platform};
use araeplay_platform::{BoxFuture, Paths, SecretError, SecretStore};
use araeplay_store::LibraryQuery;

use crate::runtime;
use crate::silent_player::SilentPlayer;

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Araeplay::Testing"]
    extern "Rust" {
        /// A wallet in memory, as `MemoryCredentialStore` of the C++ tests.
        type TestWallet;

        fn new_test_wallet() -> Box<TestWallet>;
        /// The number of saved passwords.
        fn password_count(self: &TestWallet) -> usize;
        /// The password of the only key, or an empty text.
        fn first_password(self: &TestWallet) -> String;
        /// Save a password under a key, as the application does.
        fn set_password(self: &TestWallet, key: &str, password: &str);
        /// The key of the only saved password, or an empty text.
        fn first_key(self: &TestWallet) -> String;
        fn clear(self: &TestWallet);
        /// Every call fails with this text. An empty text ends the failure.
        fn set_failure(self: &TestWallet, text: &str);
        /// A silent wallet never answers, like a wallet that waits for the user to unlock it.
        fn set_silent(self: &TestWallet, silent: bool);

        /// Keep the platform of a test application: the directories, the wallet, and a silent player.
        /// `Backend::start` starts the core with it.
        fn prepare_test_app(data_dir: &str, cache_dir: &str, wallet: &TestWallet);
        /// Stop the core of the test application and wait for it.
        fn stop_test_app();
        /// The number of songs in the library cache of the test application. -1 when the cache cannot be read.
        fn test_song_count() -> i32;
    }
}

#[derive(Default)]
struct WalletState {
    passwords: Mutex<BTreeMap<String, String>>,
    failure: Mutex<String>,
    silent: AtomicBool,
}

/// The wallet of a test. The core holds a clone of the inner state: the test reads the passwords after the core wrote them.
#[derive(Default)]
pub struct TestWallet {
    state: Arc<WalletState>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn new_test_wallet() -> Box<TestWallet> {
    Box::default()
}

impl TestWallet {
    fn password_count(&self) -> usize {
        lock(&self.state.passwords).len()
    }

    fn first_password(&self) -> String {
        lock(&self.state.passwords)
            .values()
            .next()
            .cloned()
            .unwrap_or_default()
    }

    fn first_key(&self) -> String {
        lock(&self.state.passwords)
            .keys()
            .next()
            .cloned()
            .unwrap_or_default()
    }

    fn set_password(&self, key: &str, password: &str) {
        lock(&self.state.passwords).insert(key.to_owned(), password.to_owned());
    }

    fn clear(&self) {
        lock(&self.state.passwords).clear();
    }

    fn set_failure(&self, text: &str) {
        *lock(&self.state.failure) = text.to_owned();
    }

    fn set_silent(&self, silent: bool) {
        self.state.silent.store(silent, Ordering::SeqCst);
    }
}

struct WalletStore(Arc<WalletState>);

impl WalletStore {
    /// The answer of a call. A silent wallet never answers. A failure wins over the content.
    fn answer<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut BTreeMap<String, String>) -> T + Send + 'static,
    ) -> BoxFuture<Result<T, SecretError>> {
        let state = Arc::clone(&self.0);
        Box::pin(async move {
            if state.silent.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            let failure = lock(&state.failure).clone();
            if !failure.is_empty() {
                return Err(SecretError::new(failure));
            }
            Ok(work(&mut lock(&state.passwords)))
        })
    }
}

impl SecretStore for WalletStore {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let key = key.to_owned();
        self.answer(move |passwords| passwords.get(&key).cloned())
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        let (key, secret) = (key.to_owned(), secret.to_owned());
        self.answer(move |passwords| {
            passwords.insert(key, secret);
        })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        let key = key.to_owned();
        self.answer(move |passwords| {
            passwords.remove(&key);
        })
    }
}

/// The directories of a test. The test owns them and removes them.
struct TestPaths {
    data: String,
    cache: String,
}

impl Paths for TestPaths {
    fn data_dir(&self) -> String {
        self.data.clone()
    }

    fn cache_dir(&self) -> String {
        self.cache.clone()
    }

    fn config_dir(&self) -> String {
        format!("{}/config", self.cache)
    }

    fn download_dir(&self) -> String {
        format!("{}/downloads", self.cache)
    }
}

fn prepare_test_app(data_dir: &str, cache_dir: &str, wallet: &TestWallet) {
    runtime::prepare(
        CoreConfig::default(),
        Platform {
            paths: Arc::new(TestPaths {
                data: data_dir.to_owned(),
                cache: cache_dir.to_owned(),
            }),
            secrets: Arc::new(WalletStore(Arc::clone(&wallet.state))),
            player: Box::new(|_events| Arc::new(SilentPlayer)),
            secondary_player: None,
            transport: None,
            group: None,
        },
    );
}

fn stop_test_app() {
    runtime::shutdown();
}

fn test_song_count() -> i32 {
    let Some(core) = runtime::core() else {
        return -1;
    };
    let Ok(waiter) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    else {
        return -1;
    };
    let page = waiter.block_on(core.songs(
        LibraryQuery::default(),
        PageRequest {
            offset: 0,
            limit: 1,
        },
    ));
    page.map_or(-1, |page| page.total_count)
}
