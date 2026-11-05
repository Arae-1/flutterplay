// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playbackmodes.h"

#include <algorithm>

namespace Araeplay
{
PlaybackModes::PlaybackModes(QObject *parent)
    : QObject(parent)
{
}

void PlaybackModes::setStopAfterCurrent(bool stop)
{
    if (m_stopAfterCurrent != stop) {
        m_stopAfterCurrent = stop;
        Q_EMIT stopAfterCurrentChanged();
    }
}

void PlaybackModes::setShuffleStyle(ShuffleStyle style)
{
    if (m_shuffleStyle != style) {
        m_shuffleStyle = style;
        Q_EMIT shuffleStyleChanged();
    }
}

void PlaybackModes::setAutoContinue(bool autoContinue)
{
    if (m_autoContinue != autoContinue) {
        m_autoContinue = autoContinue;
        Q_EMIT autoContinueChanged();
    }
}

void PlaybackModes::setRepeatCount(int count)
{
    count = std::clamp(count, kMinRepeatCount, kMaxRepeatCount);
    if (m_repeatCount != count) {
        m_repeatCount = count;
        Q_EMIT repeatCountChanged();
    }
}
} // namespace Araeplay
