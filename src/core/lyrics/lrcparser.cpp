// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lrcparser.h"

#include <QRegularExpression>

#include <algorithm>

namespace Araeplay
{
namespace
{
qint64 timestampToMs(const QRegularExpressionMatch &match)
{
    const qint64 minutes = match.captured(1).toLongLong();
    const qint64 seconds = match.captured(2).toLongLong();
    const QString fraction = match.captured(3);
    // One digit is tenths, two digits are hundredths, three digits are milliseconds.
    qint64 milliseconds = fraction.toLongLong();
    if (fraction.size() == 1) {
        milliseconds *= 100;
    } else if (fraction.size() == 2) {
        milliseconds *= 10;
    }
    return (minutes * 60 + seconds) * 1000 + milliseconds;
}

struct RawCue {
    qint64 startMs = 0;
    qint64 endMs = 0;
    bool hasEnd = false;
    QString text;
};

struct RawLine {
    qint64 startMs = 0;
    QString text;
    QList<RawCue> cues;
};

QList<RawCue> parseInlineCues(const QString &rawBody, qint64 lineStartMs, const QRegularExpression &inlineExpression, QString *plainText)
{
    QList<QRegularExpressionMatch> matches;
    auto it = inlineExpression.globalMatch(rawBody);
    while (it.hasNext()) {
        matches.append(it.next());
    }
    if (matches.isEmpty()) {
        *plainText = rawBody;
        return {};
    }

    QList<RawCue> cues;
    const QString leading = rawBody.left(matches.constFirst().capturedStart());
    if (!leading.isEmpty()) {
        cues.append({lineStartMs, 0, false, leading});
    }

    for (qsizetype i = 0; i < matches.size(); ++i) {
        const QRegularExpressionMatch &match = matches.at(i);
        const qint64 stampMs = timestampToMs(match);
        const qsizetype segStart = match.capturedEnd();
        const qsizetype segEnd = (i + 1 < matches.size()) ? matches.at(i + 1).capturedStart() : rawBody.size();
        const QString segment = rawBody.mid(segStart, segEnd - segStart);
        if (!cues.isEmpty() && !cues.last().hasEnd) {
            cues.last().endMs = stampMs;
            cues.last().hasEnd = true;
        }
        if (!segment.isEmpty()) {
            cues.append({stampMs, 0, false, segment});
        }
    }

    if (!cues.isEmpty() && matches.constLast().capturedEnd() == rawBody.size()) {
        while (!cues.last().text.isEmpty() && cues.last().text.back().isSpace()) {
            cues.last().text.chop(1);
        }
        if (cues.last().text.isEmpty()) {
            cues.removeLast();
        }
    }

    QString stripped = rawBody;
    stripped.remove(inlineExpression);
    *plainText = stripped.trimmed();
    return cues;
}
} // namespace

QList<LyricLine> parseLrc(const QString &lrcText)
{
    static const QRegularExpression lineExpression(QStringLiteral(R"(^((?:\[\d+:\d{2}(?:[.:]\d{1,3})?\])+)(.*)$)"));
    static const QRegularExpression stampExpression(QStringLiteral(R"(\[(\d+):(\d{2})(?:[.:](\d{1,3}))?\])"));
    static const QRegularExpression inlineExpression(QStringLiteral(R"(<(\d+):(\d{2})(?:[.:](\d{1,3}))?>)"));
    static const QRegularExpression offsetExpression(QStringLiteral(R"(^\[offset:\s*([+-]?\d+)\s*\]$)"), QRegularExpression::CaseInsensitiveOption);

    QList<RawLine> rawLinesList;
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
        const QString rawBody = lineMatch.captured(2).trimmed();

        auto stamps = stampExpression.globalMatch(lineMatch.captured(1));
        while (stamps.hasNext()) {
            const QRegularExpressionMatch stamp = stamps.next();
            const qint64 startMs = timestampToMs(stamp);
            QString text;
            QList<RawCue> cues = parseInlineCues(rawBody, startMs, inlineExpression, &text);
            rawLinesList.append({startMs, text, std::move(cues)});
        }
    }

    for (RawLine &line : rawLinesList) {
        line.startMs = std::max<qint64>(0, line.startMs - offsetMs);
        for (RawCue &cue : line.cues) {
            cue.startMs = std::max<qint64>(0, cue.startMs - offsetMs);
            if (cue.hasEnd) {
                cue.endMs = std::max<qint64>(0, cue.endMs - offsetMs);
            }
        }
        std::stable_sort(line.cues.begin(), line.cues.end(), [](const RawCue &a, const RawCue &b) {
            return a.startMs < b.startMs;
        });
    }
    std::stable_sort(rawLinesList.begin(), rawLinesList.end(), [](const RawLine &a, const RawLine &b) {
        return a.startMs < b.startMs;
    });

    QList<LyricLine> lines;
    lines.reserve(rawLinesList.size());
    for (qsizetype i = 0; i < rawLinesList.size(); ++i) {
        RawLine &rawLine = rawLinesList[i];
        QList<LyricCue> cues;
        cues.reserve(rawLine.cues.size());
        for (qsizetype j = 0; j < rawLine.cues.size(); ++j) {
            RawCue &rawCue = rawLine.cues[j];
            if (!rawCue.hasEnd) {
                if (j + 1 < rawLine.cues.size()) {
                    rawCue.endMs = rawLine.cues.at(j + 1).startMs;
                } else if (i + 1 < rawLinesList.size()) {
                    rawCue.endMs = std::max(rawCue.startMs, rawLinesList.at(i + 1).startMs);
                }
            }
            cues.append({rawCue.startMs, rawCue.endMs, std::move(rawCue.text)});
        }
        lines.append({rawLine.startMs, std::move(rawLine.text), std::move(cues)});
    }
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
