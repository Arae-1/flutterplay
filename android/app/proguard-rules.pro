# SPDX-License-Identifier: GPL-3.0-or-later
# Keep rules of the release build. The default rules of AGP (proguard-android-optimize.txt) come first.
# Media3, Coil, OkHttp, kotlinx.serialization, and AndroidX ship their own consumer rules.

# JNA (the UniFFI bindings use it). JNA finds its classes, fields, and callbacks by name and by reflection.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-dontwarn java.awt.**

# The UniFFI bindings of the Rust core. They declare JNA structures, callback interfaces, and the library interface.
-keep class local.arae.flutterplay.core.** { *; }

# The Rust library calls this method of Kotlin through JNI (name and signature).
-keepclasseswithmembers class local.arae.flutterplay.platform.TlsVerifier {
    native <methods>;
}

# rustls-platform-verifier: the Rust library calls these classes of the AAR through JNI. The AAR has no consumer rules.
-keep class org.rustls.platformverifier.** { *; }
