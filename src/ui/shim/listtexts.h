// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
/// The translated text of a field of a sort menu. The numbers are the enum "FieldText" in
/// rust/crates/flutterplay-desktop-logic/src/sort_options.rs. The shim has no logic: it only translates.
QString sortFieldText(std::uint8_t id);

/// The translated text of a part of a stream text. The numbers are the enum "Part" in the desktop crate (src/stream_format.rs):
/// 0 "%1 kbps" (number), 1 "mono", 2 "stereo", 3 "%1 channels" (number), 4 "%1 kHz" (detail).
QString streamText(std::uint8_t id, std::int32_t number, const QString &detail);
} // namespace Flutterplay::Shim
