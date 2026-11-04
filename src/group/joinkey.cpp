// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/joinkey.h"

#include <sodium.h>

#include <algorithm>

namespace Araeplay
{
namespace
{
constexpr QStringView alphabet = u"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
}

bool JoinKey::isValid(const QString &text)
{
    if (text.size() != length) {
        return false;
    }
    return std::all_of(text.cbegin(), text.cend(), [](QChar character) { return alphabet.contains(character); });
}

QString JoinKey::generate()
{
    // sodium_init is safe to call more than once. It returns -1 only when the library cannot start.
    if (sodium_init() < 0) {
        return {};
    }
    QString key;
    key.reserve(length);
    for (int i = 0; i < length; ++i) {
        // randombytes_uniform gives an unbiased value below the upper bound.
        key.append(alphabet.at(static_cast<qsizetype>(randombytes_uniform(static_cast<uint32_t>(alphabet.size())))));
    }
    return key;
}
} // namespace Araeplay
