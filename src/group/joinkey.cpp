// SPDX-License-Identifier: GPL-3.0-or-later
// The rules and the random choice are in the Rust crate araeplay_group_crypto. This file converts the strings.
#include "group/joinkey.h"

#include "group/rustbytes.h"

namespace Araeplay
{
bool JoinKey::isValid(const QString &text)
{
    const QByteArray utf8 = text.toUtf8();
    return araeplay::group::join_key_is_valid(rust::Str(utf8.constData(), static_cast<std::size_t>(utf8.size())));
}

QString JoinKey::generate()
{
    const rust::String key = araeplay::group::join_key_generate();
    return QString::fromUtf8(key.data(), static_cast<qsizetype>(key.size()));
}
} // namespace Araeplay
