// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/subsonicauth.h"

#include <QByteArray>
#include <QCryptographicHash>
#include <QRandomGenerator>

namespace Flutterplay::SubsonicAuth
{
QString makeSalt()
{
    return QString::number(QRandomGenerator::system()->generate64(), 16).rightJustified(16, QLatin1Char('0'));
}

QString makeToken(const QString &password, const QString &salt)
{
    const QByteArray input = (password + salt).toUtf8();
    return QString::fromLatin1(QCryptographicHash::hash(input, QCryptographicHash::Md5).toHex());
}
} // namespace Flutterplay::SubsonicAuth
