// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/htmltext.h"

#include <QHash>

namespace Araeplay
{
namespace
{
/// The tags that end a line: the start and the end of a block, and a line break.
bool breaksLine(const QString &name)
{
    static const QStringList names{QStringLiteral("br"),
                                   QStringLiteral("p"),
                                   QStringLiteral("div"),
                                   QStringLiteral("li"),
                                   QStringLiteral("ul"),
                                   QStringLiteral("ol"),
                                   QStringLiteral("tr"),
                                   QStringLiteral("blockquote"),
                                   QStringLiteral("h1"),
                                   QStringLiteral("h2"),
                                   QStringLiteral("h3"),
                                   QStringLiteral("h4"),
                                   QStringLiteral("h5"),
                                   QStringLiteral("h6")};
    return names.contains(name);
}

/// The character of an entity without its "&" and ";", or an empty string when the name is not known.
QString entityText(const QString &name)
{
    static const QHash<QString, QString> named{{QStringLiteral("amp"), QStringLiteral("&")},
                                               {QStringLiteral("lt"), QStringLiteral("<")},
                                               {QStringLiteral("gt"), QStringLiteral(">")},
                                               {QStringLiteral("quot"), QStringLiteral("\"")},
                                               {QStringLiteral("apos"), QStringLiteral("'")},
                                               {QStringLiteral("nbsp"), QString(QChar(0x00A0))}};
    const auto it = named.constFind(name);
    if (it != named.cend()) {
        return *it;
    }
    if (name.size() > 1 && name.startsWith(QLatin1Char('#'))) {
        bool ok = false;
        const bool hex = name.at(1) == QLatin1Char('x') || name.at(1) == QLatin1Char('X');
        const uint code = name.mid(hex ? 2 : 1).toUInt(&ok, hex ? 16 : 10);
        // A character that is not valid (zero, a surrogate, or beyond Unicode) is left out.
        if (ok && code > 0 && code <= 0x10FFFF && !QChar::isSurrogate(code) && !QChar::isNonCharacter(code)) {
            const char32_t character = code;
            return QString::fromUcs4(&character, 1);
        }
        return QString(QChar(0xFFFD));
    }
    return {};
}

/// The name of a tag in lower case, without "/" and without attributes. "<br/>" gives "br".
QString tagName(const QString &tag)
{
    qsizetype start = tag.startsWith(QLatin1Char('/')) ? 1 : 0;
    qsizetype end = start;
    while (end < tag.size() && tag.at(end).isLetterOrNumber()) {
        ++end;
    }
    return tag.mid(start, end - start).toLower();
}
} // namespace

QString plainTextFromHtml(const QString &html)
{
    QString text;
    text.reserve(html.size());
    qsizetype index = 0;
    while (index < html.size()) {
        const QChar character = html.at(index);
        if (character == QLatin1Char('<') && index + 1 < html.size()) {
            const QChar next = html.at(index + 1);
            if (next.isLetter() || next == QLatin1Char('/') || next == QLatin1Char('!') || next == QLatin1Char('?')) {
                const qsizetype close = html.indexOf(QLatin1Char('>'), index + 1);
                if (close >= 0) {
                    const QString inside = html.mid(index + 1, close - index - 1);
                    const QString name = tagName(inside);
                    const bool closing = inside.startsWith(QLatin1Char('/'));
                    index = close + 1;
                    if (!closing && (name == QLatin1String("script") || name == QLatin1String("style"))) {
                        // The content of these elements is not text. Skip to the end tag, or to the end of the input.
                        const qsizetype end = html.indexOf(QLatin1String("</") + name, index, Qt::CaseInsensitive);
                        const qsizetype endClose = end < 0 ? -1 : html.indexOf(QLatin1Char('>'), end);
                        index = endClose < 0 ? html.size() : endClose + 1;
                    } else if (breaksLine(name)) {
                        text += QLatin1Char('\n');
                    }
                    continue;
                }
            }
        }
        if (character == QLatin1Char('&')) {
            const qsizetype semicolon = html.indexOf(QLatin1Char(';'), index + 1);
            // The longest name is short. A longer distance means that this "&" is a plain character.
            if (semicolon > index + 1 && semicolon - index <= 10) {
                const QString replacement = entityText(html.mid(index + 1, semicolon - index - 1));
                if (!replacement.isEmpty()) {
                    text += replacement;
                    index = semicolon + 1;
                    continue;
                }
            }
        }
        text += character;
        ++index;
    }

    // One empty line at most, and no line break at the start or at the end. The spaces at the ends of a line go away.
    QStringList lines = text.split(QLatin1Char('\n'));
    QStringList result;
    for (QString &line : lines) {
        line = line.trimmed();
        if (line.isEmpty() && (result.isEmpty() || result.last().isEmpty())) {
            continue;
        }
        result.append(line);
    }
    while (!result.isEmpty() && result.last().isEmpty()) {
        result.removeLast();
    }
    return result.join(QLatin1Char('\n'));
}
} // namespace Araeplay
