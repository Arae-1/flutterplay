// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QStringList>

namespace Araeplay
{
/// Ordered list of song ids with a current position.
/// The current index is -1 when the queue has no current song.
class PlayQueue
{
public:
    const QStringList &ids() const { return m_ids; }
    qsizetype size() const { return m_ids.size(); }
    qsizetype currentIndex() const { return m_current; }
    QString currentId() const;

    /// Return false when the index is outside the queue.
    bool setCurrentIndex(qsizetype index);

    void append(const QString &id);
    /// Insert the song after the current song. Insert at the start when there is no current song.
    void insertNext(const QString &id);
    /// Remove one song. When the removed song is the current song, the next song becomes the current song.
    bool removeAt(qsizetype index);
    /// Move one song. The current song stays the same song.
    bool move(qsizetype from, qsizetype to);
    void clear();

private:
    bool isIndex(qsizetype index) const { return index >= 0 && index < m_ids.size(); }

    QStringList m_ids;
    qsizetype m_current = -1;
};
} // namespace Araeplay
