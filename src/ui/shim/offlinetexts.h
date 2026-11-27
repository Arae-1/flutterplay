// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
/// The translated text of a number of the offline texts (the enum OfflineText in rust/crates/flutterplay-desktop-logic/src/offline_text.rs).
/// "number" fills the place %1 of the text of an HTTP status. An empty text for the number 0. The shim has no logic: it only translates.
QString offlineText(std::uint8_t id, std::int32_t number);
} // namespace Flutterplay::Shim
