// SPDX-License-Identifier: GPL-3.0-or-later
//! The start of the TLS verifier of Android (`rustls-platform-verifier`).
//! The verifier calls the certificate checker of Android through the JVM. It needs the context of the application
//! and the Kotlin component `org.rustls:rustls-platform-verifier`. The call shall come before `CoreHandle::start`,
//! because the HTTP client of the core creates the verifier when it starts.

use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::jni_mangle;
use jni::objects::{JClass, JObject};

/// Kotlin: `TlsVerifier.start(context)`, in the package `local.arae.flutterplay.platform`.
#[jni_mangle("local.arae.flutterplay.platform.TlsVerifier")]
pub fn start_verifier<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    context: JObject<'caller>,
) {
    unowned_env
        .with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<ThrowRuntimeExAndDefault>();
}
