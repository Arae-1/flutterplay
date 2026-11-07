// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lrcparser.h"

#include <QRegularExpression>

#include <algorithm>

namespace Araeplay
{
QList<LyricLine> parseLrc(const QString &lrcText)
{
    static const QRegularExpression lineExpression(QStringLiteral(R"(^((?:\[\d+:\d{2}(?:[.:]\d{1,3})?\])+)(.*)$)"));
    static const QRegularExpression stampExpression(QStringLiteral(R"(\[(\d+):(\d{2})(?:[.:](\d{1,3}))?\])"));
    static const QRegularExpression offsetExpression(QStringLiteral(R"(^\[offset:\s*([+-]?\d+)\s*\]$)"), QRegularExpression::CaseInsensitiveOption);

    QList<LyricLine> lines;
    qint64 offsetMs = 0;
    const QStringList rawLines = lrcText.split(QRegularExpression(QStringLiteral("\r\n|\r|\n")));
    for (const QString &rawLine : rawLines) {
        const QString trimmed = rawLine.trimmed();
        const QRegularExpressionMatch offsetMatch = offsetExpression.match(trimmed);
        if (offsetMatch.hasMatch()) {
            offsetMs = offsetMatch.captured(1).toLongLong();
            continue;
        }
        const QRegularExpressionMatch lineMatch = lineExpression.match(trimmed);
        if (!lineMatch.hasMatch()) {
            continue;
        }
        const QString text = lineMatch.captured(2).trimmed();

        auto stamps = stampExpression.globalMatch(lineMatch.captured(1));
        while (stamps.hasNext()) {
            const QRegularExpressionMatch stamp = stamps.next();
            const qint64 minutes = stamp.captured(1).toLongLong();
            const qint64 seconds = stamp.captured(2).toLongLong();
            const QString fraction = stamp.captured(3);
            // One digit is tenths, two digits are hundredths, three digits are milliseconds.
            qint64 milliseconds = fraction.toLongLong();
            if (fraction.size() == 1) {
                milliseconds *= 100;
            } else if (fraction.size() == 2) {
                milliseconds *= 10;
            }
            lines.append({(minutes * 60 + seconds) * 1000 + milliseconds, text});
        }
    }
    for (LyricLine &line : lines) {
        line.startMs = std::max<qint64>(0, line.startMs - offsetMs);
    }
    std::stable_sort(lines.begin(), lines.end(), [](const LyricLine &a, const LyricLine &b) { return a.startMs < b.startMs; });
    return lines;
}

QList<LyricLine> splitPlainLyrics(const QString &text)
{
    QStringList parts = text.split(QRegularExpression(QStringLiteral("\r\n|\r|\n")));
    while (!parts.isEmpty() && parts.constFirst().trimmed().isEmpty()) {
        parts.removeFirst();
    }
    while (!parts.isEmpty() && parts.constLast().trimmed().isEmpty()) {
        parts.removeLast();
    }
    QList<LyricLine> lines;
    for (const QString &part : std::as_const(parts)) {
        lines.append({0, part.trimmed()});
    }
    return lines;
}
} // namespace Araeplay
