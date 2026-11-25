// SPDX-License-Identifier: GPL-3.0-or-later

// AGP 9 has built-in Kotlin and loads Kotlin Gradle plugin 2.2.10 by default.
// This classpath entry selects the newer version from the version catalog.
buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath(libs.kotlin.gradle.plugin)
    }
}

plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kotlin.serialization) apply false
}
