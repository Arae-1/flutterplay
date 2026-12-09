// SPDX-License-Identifier: GPL-3.0-or-later
//! `HttpApiLink`, the QObject bridge for the local HTTP REST and WebSocket remote-control server.

use std::pin::Pin;
use std::sync::{Arc, Weak};

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use flutterplay_core::Update;
use flutterplay_desktop_logic::dispatcher::{Registration, Sink};
use flutterplay_http::{HttpServerConfig, HttpServerHandle, HttpServerStatus};

use crate::qt_support::dispatcher;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, running, READ = running_value, NOTIFY = running_changed)]
        #[qproperty(QString, bound_address, READ = bound_address_value, NOTIFY = bound_address_changed)]
        #[qproperty(QString, last_error, READ = last_error_value, NOTIFY = last_error_changed)]
        type HttpApiLink = super::HttpApiLinkRust;

        #[qsignal]
        fn running_changed(self: Pin<&mut HttpApiLink>);
        #[qsignal]
        fn bound_address_changed(self: Pin<&mut HttpApiLink>);
        #[qsignal]
        fn last_error_changed(self: Pin<&mut HttpApiLink>);

        fn running_value(self: &HttpApiLink) -> bool;
        fn bound_address_value(self: &HttpApiLink) -> QString;
        fn last_error_value(self: &HttpApiLink) -> QString;

        /// Attach to the running core and register for core updates.
        #[qinvokable]
        fn start(self: Pin<&mut HttpApiLink>);
        /// Apply HTTP server configuration and update status properties.
        #[qinvokable]
        fn configure(
            self: Pin<&mut HttpApiLink>,
            enabled: bool,
            lan: bool,
            port: i32,
            cors_enabled: bool,
            token: &QString,
        );
        /// Stop the HTTP server and release its update subscription.
        #[qinvokable]
        fn shutdown(self: Pin<&mut HttpApiLink>);
    }
}

pub use ffi::HttpApiLink;

struct HttpApiSink {
    handle: Weak<HttpServerHandle>,
}

impl Sink<Update> for HttpApiSink {
    fn deliver(&self, update: Update) -> bool {
        let Some(handle) = self.handle.upgrade() else {
            return false;
        };
        handle.apply_update(&update);
        true
    }
}

#[derive(Default)]
pub struct HttpApiLinkRust {
    handle: Option<Arc<HttpServerHandle>>,
    registration: Option<Registration>,
    pending_config: Option<HttpServerConfig>,
    status: HttpServerStatus,
}

impl Drop for HttpApiLinkRust {
    fn drop(&mut self) {
        self.registration.take();
        if let Some(handle) = self.handle.take() {
            handle.shutdown();
        }
    }
}

impl HttpApiLink {
    fn running_value(&self) -> bool {
        self.rust().status.running
    }

    fn bound_address_value(&self) -> QString {
        QString::from(self.rust().status.bound_address.as_str())
    }

    fn last_error_value(&self) -> QString {
        QString::from(self.rust().status.last_error.as_str())
    }

    fn apply_status(mut self: Pin<&mut Self>, next: HttpServerStatus) {
        let (running_changed, bound_changed, error_changed) = {
            let state = self.as_mut().rust_mut().get_mut();
            let running_changed = state.status.running != next.running;
            let bound_changed = state.status.bound_address != next.bound_address;
            let error_changed = state.status.last_error != next.last_error;
            state.status = next;
            (running_changed, bound_changed, error_changed)
        };
        if running_changed {
            self.as_mut().running_changed();
        }
        if bound_changed {
            self.as_mut().bound_address_changed();
        }
        if error_changed {
            self.as_mut().last_error_changed();
        }
    }

    fn start(mut self: Pin<&mut Self>) {
        if self.rust().handle.is_some() {
            return;
        }
        let (Some(core), Some(runtime_handle)) = (runtime::core(), runtime::core_handle()) else {
            self.apply_status(HttpServerStatus {
                running: false,
                bound_address: String::new(),
                last_error: String::from("Core runtime is not started"),
            });
            return;
        };
        let handle = Arc::new(HttpServerHandle::new(core, runtime_handle));
        let sink = HttpApiSink {
            handle: Arc::downgrade(&handle),
        };
        let registration = dispatcher::global().register(|update| Some(update.clone()), sink);
        let pending = {
            let state = self.as_mut().rust_mut().get_mut();
            state.handle = Some(Arc::clone(&handle));
            state.registration = Some(registration);
            state.pending_config.take()
        };
        if let Some(config) = pending {
            let status = handle.reconfigure(config);
            self.apply_status(status);
        }
    }

    fn configure(
        mut self: Pin<&mut Self>,
        enabled: bool,
        lan: bool,
        port: i32,
        cors_enabled: bool,
        token: &QString,
    ) {
        let clamped_port = port.clamp(1024, 65535) as u16;
        let config = HttpServerConfig {
            enabled,
            lan,
            port: clamped_port,
            token: token.to_string(),
            cors_enabled,
            webui_assets: None,
        };
        let handle = self.rust().handle.clone();
        if let Some(handle) = handle {
            let status = handle.reconfigure(config);
            self.apply_status(status);
        } else {
            self.as_mut().rust_mut().get_mut().pending_config = Some(config);
        }
    }

    fn shutdown(mut self: Pin<&mut Self>) {
        let handle = {
            let state = self.as_mut().rust_mut().get_mut();
            state.registration.take();
            state.pending_config.take();
            state.handle.take()
        };
        if let Some(handle) = handle {
            handle.shutdown();
        }
        self.apply_status(HttpServerStatus::default());
    }
}
