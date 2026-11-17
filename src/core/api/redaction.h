// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>
#include <QUrl>

namespace Araeplay
{
/// The text that replaces a secret value.
inline constexpr QLatin1StringView kRedacted{"***"};

/// Return the address with the values of the query keys u, t, s, p, apiKey, c, and v replaced by "***".
/// The key names stay. A password in the user information of the address is replaced too.
/// A Subsonic request address holds the user name, the login token, and the salt in its query.
QUrl redactUrl(const QUrl &url);

/// Return the text with the secret query values of every http and https address replaced by "***".
/// Use it for each text that can hold an address, for example the error text of Qt or a log line.
QString redactText(const QString &text);
} // namespace Araeplay
