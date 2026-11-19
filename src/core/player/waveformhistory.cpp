// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/waveformhistory.h"

#include <algorithm>
#include <cmath>

namespace Araeplay
{
WaveformHistory::WaveformHistory()
    : m_columns(kColumns)
{
}

void WaveformHistory::push(float minimum, float maximum)
{
    // A value that is not a number is silence.
    minimum = std::isnan(minimum) ? 0.0F : std::clamp(minimum, -1.0F, 1.0F);
    maximum = std::isnan(maximum) ? 0.0F : std::clamp(maximum, -1.0F, 1.0F);
    m_columns.pop_front();
    m_columns.push_back({std::min(minimum, maximum), std::max(minimum, maximum)});
}

void WaveformHistory::reset()
{
    std::fill(m_columns.begin(), m_columns.end(), Column{});
}

QList<WaveformHistory::Column> WaveformHistory::columns() const
{
    return QList<Column>(m_columns.begin(), m_columns.end());
}

bool WaveformHistory::isSilent() const
{
    return std::all_of(m_columns.begin(), m_columns.end(), [](const Column &column) {
        return column == Column{};
    });
}
} // namespace Araeplay
