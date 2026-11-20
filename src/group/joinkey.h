// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// Join key of a group session: 6 characters from 0-9, A-Z, and a-z.
/// The key is the password of the key exchange. It is never sent on the network.
class JoinKey
{
public:
    static constexpr int length = 6;

    /// Return true when the text has the right length and only allowed characters.
    static bool isValid(const QString &text);

    /// Make a new random key with the random generator of the operating system. Return an empty text when the system gives no random bytes.
    static QString generate();
};
} // namespace Araeplay
