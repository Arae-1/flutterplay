// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/presencetext.h"

#include <QStringList>

#include <cmath>

namespace Araeplay
{
namespace
{
QString formatDuration(qint64 durationMs)
{
    if (durationMs <= 0) {
        return {};
    }
    const qint64 seconds = durationMs / 1000;
    const qint64 hours = seconds / 3600;
    const qint64 minutes = (seconds / 60) % 60;
    const qint64 rest = seconds % 60;
    if (hours > 0) {
        return QStringLiteral("%1:%2:%3").arg(hours).arg(minutes, 2, 10, QLatin1Char('0')).arg(rest, 2, 10, QLatin1Char('0'));
    }
    return QStringLiteral("%1:%2").arg(minutes).arg(rest, 2, 10, QLatin1Char('0'));
}

QString formatSpeed(double speed)
{
    // At most two decimals, with no trailing zeros. The text does not depend on the locale.
    QString text = QString::number(std::round(speed * 100.0) / 100.0, 'f', 2);
    while (text.endsWith(QLatin1Char('0'))) {
        text.chop(1);
    }
    if (text.endsWith(QLatin1Char('.'))) {
        text.chop(1);
    }
    return text + QLatin1Char('x');
}

bool value(const QString &name, const TrackInfo &track, double speed, QString *result)
{
    if (name == QLatin1String("title")) {
        *result = track.title;
    } else if (name == QLatin1String("artist")) {
        *result = track.artist;
    } else if (name == QLatin1String("album")) {
        *result = track.album;
    } else if (name == QLatin1String("genre")) {
        *result = track.genre;
    } else if (name == QLatin1String("year")) {
        *result = track.year > 0 ? QString::number(track.year) : QString();
    } else if (name == QLatin1String("track")) {
        *result = track.trackNumber > 0 ? QString::number(track.trackNumber) : QString();
    } else if (name == QLatin1String("duration")) {
        *result = formatDuration(track.durationMs);
    } else if (name == QLatin1String("speed")) {
        *result = formatSpeed(speed);
    } else {
        return false;
    }
    return true;
}
} // namespace

QStringList placeholderNames()
{
    return {QStringLiteral("title"),
            QStringLiteral("artist"),
            QStringLiteral("album"),
            QStringLiteral("year"),
            QStringLiteral("track"),
            QStringLiteral("duration"),
            QStringLiteral("genre"),
            QStringLiteral("speed")};
}

QString expandTemplate(const QString &text, const TrackInfo &track, double speed)
{
    QString result;
    qsizetype i = 0;
    while (i < text.size()) {
        if (text.at(i) != QLatin1Char('{')) {
            result.append(text.at(i++));
            continue;
        }
        const qsizetype close = text.indexOf(QLatin1Char('}'), i + 1);
        QString replacement;
        const QString name = close < 0 ? QString() : text.mid(i + 1, close - i - 1);
        // A "{" inside the name means that the first "{" is plain text: the name starts at the last one.
        if (close >= 0 && !name.contains(QLatin1Char('{')) && value(name, track, speed, &replacement)) {
            result.append(replacement);
            i = close + 1;
        } else {
            result.append(text.at(i++));
        }
    }
    return result;
}

QString fitFieldText(const QString &text)
{
    QString clean = text;
    for (QChar &character : clean) {
        if (character.category() == QChar::Other_Control) {
            character = QLatin1Char(' ');
        }
    }
    clean = clean.trimmed();
    if (clean.isEmpty()) {
        return {};
    }
    if (clean.size() > kMaxFieldLength) {
        qsizetype end = kMaxFieldLength - 1;
        // Do not cut between the two halves of a surrogate pair.
        if (clean.at(end - 1).isHighSurrogate()) {
            --end;
        }
        clean = clean.left(end).trimmed() + QChar(0x2026);
    }
    if (clean.size() < kMinFieldLength) {
        clean.append(QChar(0x00A0));
    }
    return clean;
}

QString renderField(const QString &text, const TrackInfo &track, double speed)
{
    return fitFieldText(expandTemplate(text, track, speed));
}
} // namespace Araeplay
