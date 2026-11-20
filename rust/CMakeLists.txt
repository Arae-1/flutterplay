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
file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/rust-toolchain.toml _araeplay_rust_channel REGEX "^channel *=")
string(REGEX REPLACE "^channel *= *\"([^\"]+)\".*$" "\\1" Rust_TOOLCHAIN "${_araeplay_rust_channel}")
message(STATUS "Rust toolchain of rust-toolchain.toml: ${Rust_TOOLCHAIN}")

FetchContent_MakeAvailable(Corrosion CxxQt)

set(_araeplay_crates araeplay_hello araeplay_theme araeplay_lyrics araeplay_group_ffi)
if(BUILD_TESTING)
    # The test bridge of the group crypto. Only test targets link it. The product targets never link it.
    list(APPEND _araeplay_crates araeplay_group_ffi_testing)
endif()
cxx_qt_import_crate(
    MANIFEST_PATH ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml
    CRATES ${_araeplay_crates}
    LOCKED
    QT_MODULES Qt6::Core)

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

# The Rust role of the group cross test (the example grouptest of araeplay_group). The cross tests of src/group run it.
set(ARAEPLAY_RUST_GROUPTEST ${CMAKE_CURRENT_BINARY_DIR}/cargo-test/debug/examples/grouptest CACHE INTERNAL
    "The Rust role of the group cross test")
add_test(NAME rust_grouptest_build
    COMMAND $<TARGET_FILE:Rust::Cargo> build -p araeplay_group --example grouptest --locked
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
set_tests_properties(rust_grouptest_build PROPERTIES FIXTURES_SETUP rust_grouptest)
foreach(check IN ITEMS rust_cargo_test rust_cargo_clippy rust_cargo_fmt rust_grouptest_build)
    # Cargo of the toolchain needs rustc in PATH.
    set_tests_properties(${check} PROPERTIES
        ENVIRONMENT "CARGO_TARGET_DIR=${CMAKE_CURRENT_BINARY_DIR}/cargo-test"
        ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Rust::Cargo>"
        RESOURCE_LOCK rust_cargo_target
        TIMEOUT 1800)
endforeach()
set_property(TEST rust_cargo_test APPEND PROPERTY
    ENVIRONMENT "ARAEPLAY_FAKESERVER=$<TARGET_FILE:araeplay-fakeserver>")

add_subdirectory(autotests)
