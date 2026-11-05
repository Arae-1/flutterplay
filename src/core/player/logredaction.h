// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// Remove the query part of every http and https address in a text.
/// A stream address holds the user name and the login token in its query. Log text from mpv can hold such an address.
QString redactUrlQueries(const QString &text);
} // namespace Araeplay
