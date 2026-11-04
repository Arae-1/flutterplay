// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QJsonObject>

namespace Araeplay::NativeParser
{
/// Parse one item of the "song" list of the Navidrome native API.
/// The native API gives no cover art id. The field coverArtId stays empty.
Song parseSong(const QJsonObject &object);
} // namespace Araeplay::NativeParser
