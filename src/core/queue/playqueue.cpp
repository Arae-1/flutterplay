// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playqueue.h"

namespace Araeplay
{
QString PlayQueue::currentId() const
{
    return isIndex(m_current) ? m_ids.at(m_current) : QString();
}

bool PlayQueue::setCurrentIndex(qsizetype index)
{
    if (!isIndex(index)) {
        return false;
    }
    m_current = index;
    return true;
}

void PlayQueue::append(const QString &id)
{
    m_ids.append(id);
    if (m_current < 0) {
        m_current = 0;
    }
}

void PlayQueue::insertNext(const QString &id)
{
    m_ids.insert(m_current + 1, id);
    if (m_current < 0) {
        m_current = 0;
    }
}

bool PlayQueue::removeAt(qsizetype index)
{
    if (!isIndex(index)) {
        return false;
    }
    m_ids.removeAt(index);
    if (m_ids.isEmpty()) {
        m_current = -1;
    } else if (index < m_current) {
        --m_current;
    } else if (m_current >= m_ids.size()) {
        m_current = m_ids.size() - 1;
    }
    return true;
}

bool PlayQueue::move(qsizetype from, qsizetype to)
{
    if (!isIndex(from) || !isIndex(to)) {
        return false;
    }
    m_ids.move(from, to);
    if (from == m_current) {
        m_current = to;
    } else if (from < m_current && to >= m_current) {
        --m_current;
    } else if (from > m_current && to <= m_current) {
        ++m_current;
    }
    return true;
}

void PlayQueue::clear()
{
    m_ids.clear();
    m_current = -1;
}
} // namespace Araeplay
