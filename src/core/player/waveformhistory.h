// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/audioanalysis.h"

#include <QList>

#include <deque>

namespace Araeplay
{
/// The last blocks of the signal for the waveform of the visualiser: for each block the smallest and the largest sample.
/// The newest block is at the end. A new block pushes the oldest block out.
class WaveformHistory
{
public:
    /// The number of blocks that the history keeps.
    static constexpr int kColumns = 64;

    struct Column {
        float minimum = 0.0F;
        float maximum = 0.0F;
        friend bool operator==(const Column &, const Column &) = default;
    };

    WaveformHistory();

    /// Add the extreme samples of a block. The values are moved into the range from -1 to 1.
    void push(float minimum, float maximum);
    /// Add a block of silence.
    void pushSilence()
    {
        push(0.0F, 0.0F);
    }
    void reset();

    /// The columns from the oldest to the newest. The list always has kColumns entries.
    QList<Column> columns() const;
    /// True when all columns are silent.
    bool isSilent() const;

private:
    std::deque<Column> m_columns;
};
} // namespace Araeplay
