// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/redaction.h"

#include <QRegularExpression>
#include <QStringList>
#include <QUrlQuery>

namespace Araeplay
{
namespace
{
const QStringList &secretKeys()
{
    static const QStringList keys{QStringLiteral("u"), QStringLiteral("t"), QStringLiteral("s"), QStringLiteral("p"),
                                  QStringLiteral("apiKey"), QStringLiteral("c"), QStringLiteral("v")};
    return keys;
}
} // namespace

QUrl redactUrl(const QUrl &url)
{
    QUrl result = url;
    if (!result.password().isEmpty()) {
        result.setPassword(kRedacted.toString());
    }
    if (!result.hasQuery()) {
        return result;
    }
    QUrlQuery query(result);
    for (const QString &key : secretKeys()) {
        if (query.hasQueryItem(key)) {
            const int count = query.allQueryItemValues(key).size();
            query.removeAllQueryItems(key);
            for (int i = 0; i < count; ++i) {
                query.addQueryItem(key, kRedacted.toString());
            }
        }
    }
    result.setQuery(query);
    return result;
}

QString redactText(const QString &text)
{
    // A value ends at "&", at "#", at white space, or at a quote.
    static const QRegularExpression value(QStringLiteral(R"(([?&](?:u|t|s|p|apiKey|c|v))=[^&#\s"']*)"), QRegularExpression::CaseInsensitiveOption);
    // A password in the user information of an address: "scheme://user:password@host".
    static const QRegularExpression userInfo(QStringLiteral(R"((https?://[^/:@\s"']*):[^/@\s"']*@)"), QRegularExpression::CaseInsensitiveOption);
    QString result = text;
    result.replace(value, QStringLiteral("\\1=***"));
    result.replace(userInfo, QStringLiteral("\\1:***@"));
    return result;
}
} // namespace Araeplay
