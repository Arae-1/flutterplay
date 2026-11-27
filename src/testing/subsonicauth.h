// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Flutterplay
{
/// Token authentication of the Subsonic API: token = md5(password + salt), written in lower case hexadecimal.
namespace SubsonicAuth
{
/// A new random salt of 16 hexadecimal characters.
QString makeSalt();

/// The token for the password and the salt.
QString makeToken(const QString &password, const QString &salt);
} // namespace SubsonicAuth
} // namespace Flutterplay
