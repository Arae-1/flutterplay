// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/queueschedule.h"

#include <KLocalizedString>

#include <QDateTime>
#include <QLocale>
#include <QTime>

#include <algorithm>
#include <cstdint>

namespace Flutterplay::Shim
{
std::int64_t queueNowEpochMs()
{
    return QDateTime::currentMSecsSinceEpoch();
}

QString queueClockText(std::int64_t epochMs)
{
    return QLocale().toString(QDateTime::fromMSecsSinceEpoch(epochMs).time(), QLocale::ShortFormat);
}

QString queueNowText()
{
    return i18nc("@info the song plays now", "now");
}

QString queueWidestText()
{
    const QString clock = QLocale().toString(QTime(10, 48), QLocale::ShortFormat);
    const QString length = QStringLiteral("00:00:00");
    const QString now = queueNowText();
    return std::max({clock, length, now}, [](const QString &a, const QString &b) { return a.size() < b.size(); });
}
} // namespace Flutterplay::Shim
