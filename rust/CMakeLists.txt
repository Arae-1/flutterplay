# SPDX-License-Identifier: GPL-3.0-or-later
# The Rust workspace. Corrosion builds the crates, and cxx-qt-cmake links them to the C++ targets.
# The first configure needs the network (the two CMake projects below and the crates of Cargo.lock).
# Later configures and builds use the sources that are in the build directory and in the cargo cache.
include(FetchContent)

# The pins. Corrosion is declared first, so cxx-qt-cmake uses this version and not its own.
FetchContent_Declare(Corrosion
    GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
    GIT_TAG v0.6.1
    GIT_SHALLOW TRUE
    UPDATE_DISCONNECTED TRUE)
FetchContent_Declare(CxxQt
    GIT_REPOSITORY https://github.com/KDAB/cxx-qt-cmake.git
    GIT_TAG 0.10.0
    GIT_SHALLOW TRUE
    UPDATE_DISCONNECTED TRUE)

# Corrosion does not read rust-toolchain.toml. Give it the pinned channel, so the build uses the toolchain of the file.
file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/rust-toolchain.toml _flutterplay_rust_channel REGEX "^channel *=")
string(REGEX REPLACE "^channel *= *\"([^\"]+)\".*$" "\\1" Rust_TOOLCHAIN "${_flutterplay_rust_channel}")
message(STATUS "Rust toolchain of rust-toolchain.toml: ${Rust_TOOLCHAIN}")

FetchContent_MakeAvailable(Corrosion CxxQt)

set(_flutterplay_crates flutterplay_hello flutterplay_theme flutterplay_lyrics)
cxx_qt_import_crate(
    MANIFEST_PATH ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml
    CRATES ${_flutterplay_crates}
    LOCKED
    # Qt Gui and Qt Quick: the bridge of flutterplay_desktop uses QWindow, QColor, QQuickItem, and QSGNode.
    QT_MODULES Qt6::Core Qt6::Gui Qt6::Quick)
if(BUILD_TESTING)
    cxx_qt_import_crate(
        MANIFEST_PATH ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml
        CRATES flutterplay_desktop
        FEATURES test-hooks
        LOCKED
        QT_MODULES Qt6::Core Qt6::Gui Qt6::Quick)
else()
    cxx_qt_import_crate(
        MANIFEST_PATH ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml
        CRATES flutterplay_desktop
        LOCKED
        QT_MODULES Qt6::Core Qt6::Gui Qt6::Quick)
endif()

# The desktop crate reads the library database with the SQLite of the system, the copy that the Qt SQL driver uses. One process shall hold
# one copy of SQLite only (RUST_PLAN.md, section 6.2), so the crate does not use the bundled SQLite. The link needs libsqlite3.so, the file
# that the package sqlite-devel installs. Without that package, give a directory that holds a libsqlite3.so that points at the library.
set(FLUTTERPLAY_SQLITE3_LIB_DIR "" CACHE PATH "A directory with libsqlite3.so, for a system without the package sqlite-devel")
target_link_libraries(flutterplay_desktop-static INTERFACE sqlite3)
if(FLUTTERPLAY_SQLITE3_LIB_DIR)
    corrosion_set_env_vars(flutterplay_desktop SQLITE3_LIB_DIR=${FLUTTERPLAY_SQLITE3_LIB_DIR})
    target_link_directories(flutterplay_desktop-static INTERFACE ${FLUTTERPLAY_SQLITE3_LIB_DIR})
endif()

# The desktop crate calls the C++ shim (src/ui/shim: the translated texts and Qt helpers). The dependency goes one way: it does not use the crate.
# flutterplay_mpv (via libmpv2-sys) also calls libmpv, so final binaries linking the static crate need PkgConfig::MPV at link time, just as sqlite3 does.
target_link_libraries(flutterplay_desktop-static INTERFACE Flutterplay::shim $<LINK_ONLY:PkgConfig::MPV>)

if(NOT BUILD_TESTING)
    return()
endif()

# The workspace checks. They use their own target directory, because cargo builds the tests with other settings.
# --locked stops a change of Cargo.lock. Cargo needs no network when the crates are in the cargo cache.
# The checks share the target directory, so they take one resource lock and run one after the other.
add_test(NAME rust_cargo_test
    COMMAND $<TARGET_FILE:Rust::Cargo> test --workspace --locked
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
add_test(NAME rust_cargo_clippy
    COMMAND $<TARGET_FILE:Rust::Cargo> clippy --workspace --all-targets --locked -- -D warnings
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
add_test(NAME rust_cargo_fmt
    COMMAND $<TARGET_FILE:Rust::Cargo> fmt --all --check
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

foreach(check IN ITEMS rust_cargo_test rust_cargo_clippy rust_cargo_fmt)
    # Cargo of the toolchain needs rustc in PATH.
    set_tests_properties(${check} PROPERTIES
        ENVIRONMENT "CARGO_TARGET_DIR=${CMAKE_CURRENT_BINARY_DIR}/cargo-test"
        ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Rust::Cargo>"
        RESOURCE_LOCK rust_cargo_target
        TIMEOUT 1800)
endforeach()
set_property(TEST rust_cargo_test APPEND PROPERTY
    ENVIRONMENT "FLUTTERPLAY_FAKESERVER=$<TARGET_FILE:flutterplay-fakeserver>")

add_test(NAME rust_core_boundary
    COMMAND bash ${CMAKE_SOURCE_DIR}/tools/mobile/check-core-boundary.sh
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
set_tests_properties(rust_core_boundary PROPERTIES
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Rust::Cargo>"
    TIMEOUT 120)

add_subdirectory(autotests)
