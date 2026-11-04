// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lrcparser.h"

#include <QRegularExpression>

#include <algorithm>

namespace Araeplay
{
QList<LyricLine> parseLrc(const QString &lrcText)
{
    static const QRegularExpression lineExpression(QStringLiteral(R"(^((?:\[\d{1,}:\d{2}(?:[.:]\d{1,3})?\])+)(.*)$)"));
    static const QRegularExpression stampExpression(QStringLiteral(R"(\[(\d+):(\d{2})(?:[.:](\d{1,3}))?\])"));

    QList<LyricLine> lines;
    const QStringList rawLines = lrcText.split(QLatin1Char('\n'));
    for (const QString &rawLine : rawLines) {
        const QRegularExpressionMatch lineMatch = lineExpression.match(rawLine.trimmed());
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
    std::stable_sort(lines.begin(), lines.end(), [](const LyricLine &a, const LyricLine &b) { return a.startMs < b.startMs; });
    return lines;
}
} // namespace Araeplay
