// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/listtexts.h"

#include <KLocalizedString>

namespace Araeplay::Shim
{
// The order of the cases is the order of the parts in rust/crates/araeplay-desktop/src/stream_format.rs.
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
} // namespace Araeplay::Shim
