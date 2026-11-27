// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/listtexts.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
// The order of the cases is the order of the enum "FieldText" in rust/crates/flutterplay-desktop-logic/src/sort_options.rs.
QString sortFieldText(std::uint8_t id)
{
    switch (id) {
    case 0:
        return i18nc("@item:inlistbox sort order", "Album order");
    case 1:
        return i18nc("@item:inlistbox sort order", "Playlist order");
    case 2:
        return i18nc("@item:inlistbox sort order", "Name");
    case 3:
        return i18nc("@item:inlistbox sort order", "Time");
    case 4:
        return i18nc("@item:inlistbox sort order", "Title");
    case 5:
        return i18nc("@item:inlistbox sort order", "Artist");
    case 6:
        return i18nc("@item:inlistbox sort order", "Album");
    case 7:
        return i18nc("@item:inlistbox sort order", "Year");
    case 8:
        return i18nc("@item:inlistbox sort order", "Date added");
    case 9:
        return i18nc("@item:inlistbox sort order", "Play count");
    case 10:
        return i18nc("@item:inlistbox sort order", "Rating");
    case 11:
        return i18nc("@item:inlistbox sort order", "Album count");
    case 12:
        return i18nc("@item:inlistbox sort order", "Song count");
    case 13:
        return i18nc("@item:inlistbox sort order", "Duration");
    case 14:
        return i18nc("@item:inlistbox sort order", "Date changed");
    case 15:
        return i18nc("@item:inlistbox sort order", "Best match");
    }
    return {};
}

// The order of the cases is the order of the parts in rust/crates/flutterplay-desktop/src/stream_format.rs.
QString streamText(std::uint8_t id, std::int32_t number, const QString &detail)
{
    switch (id) {
    case 0:
        return i18nc("@info bit rate in kilobits per second", "%1 kbps", QString::number(number));
    case 1:
        return i18nc("@info audio channel layout", "mono");
    case 2:
        return i18nc("@info audio channel layout", "stereo");
    case 3:
        return i18ncp("@info audio channel layout", "%1 channel", "%1 channels", number);
    case 4:
        return i18nc("@info sample rate in kilohertz", "%1 kHz", detail);
    }
    return {};
}
} // namespace Flutterplay::Shim
