// SPDX-License-Identifier: GPL-3.0-or-later
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

val minSdkLevel = 36
val abis = listOf("arm64-v8a", "x86_64")

// The Rust workspace and the places of the generated files. The generated files stay in the build directory.
val rustDir = rootProject.layout.projectDirectory.dir("../rust")
val rustJniLibs = layout.buildDirectory.dir("rust/jniLibs")
val uniffiKotlin = layout.buildDirectory.dir("generated/source/uniffi/kotlin")

// The Kotlin part of rustls-platform-verifier shall have the version of the Rust crate rustls-platform-verifier-android
// (the README of the crate says so). The version comes from Cargo.lock, so that the two cannot differ.
val rustlsVerifierVersion: String = rustDir.file("Cargo.lock").asFile.readText()
    .let { Regex("""name = "rustls-platform-verifier-android"\s+version = "([^"]+)"""").find(it) }
    ?.groupValues?.get(1)
    ?: error("rustls-platform-verifier-android is not in rust/Cargo.lock")

// Release signing. The keystore and the passwords stay outside the repository. Gradle reads each value from the Gradle properties
// (`gradle.properties` in the Gradle user home) or from an environment variable of the same name.
class ReleaseSigning(private val read: (String) -> String?) {
    val keystore = read("FLUTTERPLAY_KEYSTORE")
    val storePassword = read("FLUTTERPLAY_KEYSTORE_PASSWORD")
    val keyAlias = read("FLUTTERPLAY_KEY_ALIAS")
    val keyPassword = read("FLUTTERPLAY_KEY_PASSWORD")
    val missing = listOf(
        "FLUTTERPLAY_KEYSTORE" to keystore,
        "FLUTTERPLAY_KEYSTORE_PASSWORD" to storePassword,
        "FLUTTERPLAY_KEY_ALIAS" to keyAlias,
        "FLUTTERPLAY_KEY_PASSWORD" to keyPassword,
    ).filter { it.second.isNullOrBlank() }.map { it.first }
    val complete get() = missing.isEmpty()
}

val releaseSigning = ReleaseSigning { name ->
    providers.gradleProperty(name).orElse(providers.environmentVariable(name)).orNull
}

android {
    namespace = "local.arae.flutterplay"
    // The installed platform is android-37.2. The minor level selects it.
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "local.arae.flutterplay"
        minSdk = minSdkLevel
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            abiFilters += abis
        }
    }

    signingConfigs {
        // Only a release build uses this key. Without the settings, the debug build still works (see checkReleaseSigning).
        if (releaseSigning.complete) {
            create("release") {
                storeFile = file(releaseSigning.keystore!!)
                storePassword = releaseSigning.storePassword
                keyAlias = releaseSigning.keyAlias
                keyPassword = releaseSigning.keyPassword
            }
        }
    }

    buildTypes {
        release {
            optimization {
                enable = true
            }
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
        create("benchmark") {
            initWith(getByName("release"))
            isDebuggable = false
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += listOf("release", "debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets.getByName("main") {
        jniLibs.directories.add(rustJniLibs.get().asFile.path)
        kotlin.directories.add(uniffiKotlin.get().asFile.path)
    }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.navigation3.runtime)
    implementation(libs.androidx.navigation3.ui)
    implementation(libs.kotlinx.serialization.core)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.coroutines.guava)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.viewmodel.navigation3)
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)
    implementation(libs.okhttp)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.datasource.okhttp)
    implementation(libs.media3.session)
    implementation("org.rustls:rustls-platform-verifier:$rustlsVerifierVersion")
    // The UniFFI bindings need JNA. The library comes as an AAR, because it holds the native library for Android.
    implementation("net.java.dev.jna:jna:${libs.versions.jna.get()}@aar")

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver3)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.compose.ui.test.junit4.accessibility)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
    // Workaround for consistent resolution: the test classpath shall match the debug classpath, and Espresso needs a newer version of this
    // annotation jar than the one that the app resolves. The jar has annotations only. The release build does not use it.
    debugImplementation(libs.errorprone.annotations)
}

// The Rust sources. A change in one of these files runs the Rust tasks again.
val rustSources = fileTree(rustDir) {
    include("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/**", "crates/**")
    exclude("**/target/**")
}

// Builds the Rust library for each ABI. cargo-ndk writes the files in the jniLibs layout.
val buildRustLibraries = tasks.register<Exec>("buildRustLibraries") {
    group = "rust"
    description = "Builds the Rust library of the app for each ABI with cargo-ndk."
    workingDir = rustDir.asFile
    inputs.files(rustSources).withPropertyName("rustSources").withPathSensitivity(PathSensitivity.RELATIVE)
    outputs.dir(rustJniLibs).withPropertyName("jniLibs")
    environment("CARGO_NDK_PLATFORM", minSdkLevel.toString())
    val ndkDirectory = androidComponents.sdkComponents.ndkDirectory
    doFirst {
        environment("ANDROID_NDK_HOME", ndkDirectory.get().asFile.path)
    }
    commandLine(
        listOf("cargo", "ndk") + abis.flatMap { listOf("-t", it) } +
            listOf("-o", rustJniLibs.get().asFile.path, "build", "--release", "--locked", "-p", "flutterplay_android")
    )
}

// Generates the Kotlin bindings from the metadata of the arm64 library (UniFFI library mode).
val generateUniffiBindings = tasks.register<Exec>("generateUniffiBindings") {
    group = "rust"
    description = "Generates the Kotlin bindings of the Rust library with the UniFFI bindgen."
    dependsOn(buildRustLibraries)
    val library = rustJniLibs.map { it.file("arm64-v8a/libflutterplay_android.so") }
    workingDir = rustDir.asFile
    inputs.file(library).withPropertyName("library")
    inputs.files(rustSources).withPropertyName("rustSources").withPathSensitivity(PathSensitivity.RELATIVE)
    outputs.dir(uniffiKotlin).withPropertyName("kotlinSources")
    doFirst {
        delete(uniffiKotlin.get().asFile)
    }
    commandLine(
        "cargo", "run", "--locked", "-p", "uniffi-bindgen", "--",
        "generate", "--library", library.get().asFile.path,
        "--language", "kotlin", "--no-format", "--out-dir", uniffiKotlin.get().asFile.path
    )
}

val buildRust = tasks.register("buildRust") {
    group = "rust"
    description = "Builds the Rust library and generates the Kotlin bindings."
    dependsOn(buildRustLibraries, generateUniffiBindings)
}

tasks.named("preBuild") {
    dependsOn(buildRust)
}

// A release build without a key would give an unsigned APK. This task stops it with a clear message. The debug build does not need it.
val checkReleaseSigning = tasks.register("checkReleaseSigning") {
    group = "verification"
    description = "Fails when the release signing settings or the keystore file are missing."
    val missing = releaseSigning.missing
    val keystore = releaseSigning.keystore
    doLast {
        if (missing.isNotEmpty()) {
            throw GradleException(
                "Release signing is not set up. Set " + missing.joinToString(", ") +
                    " in the Gradle properties or in the environment. See docs/android/ANDROID_ARCHITECTURE.md, section 10.",
            )
        }
        if (!file(keystore!!).isFile) {
            throw GradleException("The keystore file of FLUTTERPLAY_KEYSTORE does not exist. See docs/android/ANDROID_ARCHITECTURE.md, section 10.")
        }
    }
}

tasks.matching { it.name == "preReleaseBuild" }.configureEach {
    dependsOn(checkReleaseSigning)
}
