// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/actionids.h"

namespace Araeplay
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
} // namespace Araeplay
