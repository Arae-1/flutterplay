// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/logredaction.h"

#include <QRegularExpression>

namespace Araeplay
{
QString redactUrlQueries(const QString &text)
{
    // The query ends at a character that cannot be in an address: white space or a quote.
    static const QRegularExpression query(QStringLiteral(R"((https?://[^\s"'?#]*)\?[^\s"']*)"), QRegularExpression::CaseInsensitiveOption);
    QString result = text;
    return result.replace(query, QStringLiteral("\\1?<redacted>"));
}
} // namespace Araeplay
