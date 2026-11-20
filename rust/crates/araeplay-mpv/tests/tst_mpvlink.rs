// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_mpvlink.cpp`: the program links against a libmpv with the client API 2 or newer.

#[test]
fn client_api_is_version_two_or_newer() {
    let major = araeplay_mpv::ffi::client_api_version() >> 16;
    assert!(major >= 2, "libmpv client API 2 or newer is required");
}
