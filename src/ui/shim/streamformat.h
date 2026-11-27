// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The fields of the gadgets Song and StreamInfo that the Rust object StreamFormat reads. The shim has no logic: each function gives one
// field. The Rust side does not copy the layout of the gadgets.
#include "ui/shim/recordsdata.h"
#include "ui/shim/streaminfo.h"

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
inline QString songSuffix(const Song &song)
{
    return song.suffix;
}

inline std::int32_t songBitRate(const Song &song)
{
    return song.bitRate;
}

inline QString streamCodec(const StreamInfo &info)
{
    return info.codec;
}

inline std::int32_t streamBitRate(const StreamInfo &info)
{
    return info.bitRate;
}

inline std::int32_t streamSampleRate(const StreamInfo &info)
{
    return info.sampleRate;
}

inline std::int32_t streamChannels(const StreamInfo &info)
{
    return info.channels;
}
} // namespace Flutterplay::Shim
