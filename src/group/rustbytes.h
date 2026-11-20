// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Conversions between Qt byte arrays and the types of the cxx bridge of araeplay_group_ffi. Only the .cpp files of the group module include this header.
#include "araeplay_group_ffi/src/crypto.cxx.h"

#include <QByteArray>
#include <QByteArrayView>

#include <cstdint>

namespace Araeplay::RustBytes
{
inline rust::Slice<const std::uint8_t> view(QByteArrayView data)
{
    return rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t *>(data.constData()), static_cast<std::size_t>(data.size()));
}

/// A writable view. The array must not be shared with another array, or the write detaches it.
inline rust::Slice<std::uint8_t> writable(QByteArray &data)
{
    return rust::Slice<std::uint8_t>(reinterpret_cast<std::uint8_t *>(data.data()), static_cast<std::size_t>(data.size()));
}

template<std::size_t N>
rust::Slice<std::uint8_t> writable(std::array<unsigned char, N> &data)
{
    return rust::Slice<std::uint8_t>(data.data(), N);
}

inline QByteArray toArray(const rust::Vec<std::uint8_t> &data)
{
    return QByteArray(reinterpret_cast<const char *>(data.data()), static_cast<qsizetype>(data.size()));
}
} // namespace Araeplay::RustBytes
