// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/actionids.h"

namespace Flutterplay
{
QStringList globalActionIds()
{
    return {
        QStringLiteral("play-pause"),
        QStringLiteral("stop"),
        QStringLiteral("next"),
        QStringLiteral("previous"),
        QStringLiteral("volume-up"),
        QStringLiteral("volume-down"),
    };
}
} // namespace Flutterplay
