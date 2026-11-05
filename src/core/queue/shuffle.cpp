// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/shuffle.h"

#include <QHash>

#include <algorithm>
#include <cmath>
#include <numeric>
#include <tuple>

namespace Araeplay
{
namespace
{
QList<int> randomOrder(qsizetype count, QRandomGenerator &random)
{
    QList<int> order(count);
    std::iota(order.begin(), order.end(), 0);
    // Fisher-Yates.
    for (qsizetype i = count - 1; i > 0; --i) {
        std::swap(order[i], order[random.bounded(static_cast<quint32>(i + 1))]);
    }
    return order;
}

QList<int> albumOrder(const QList<Song> &songs, QRandomGenerator &random)
{
    // The albums in the order of their first song. An empty album id gives each song its own group.
    QList<QList<int>> groups;
    QHash<QString, qsizetype> groupOfAlbum;
    for (int i = 0; i < songs.size(); ++i) {
        const QString &albumId = songs.at(i).albumId;
        const auto found = albumId.isEmpty() ? groupOfAlbum.end() : groupOfAlbum.find(albumId);
        if (found == groupOfAlbum.end()) {
            if (!albumId.isEmpty()) {
                groupOfAlbum.insert(albumId, groups.size());
            }
            groups.append(QList<int>{i});
        } else {
            groups[found.value()].append(i);
        }
    }
    QList<int> order;
    order.reserve(songs.size());
    for (const int group : randomOrder(groups.size(), random)) {
        QList<int> &members = groups[group];
        std::stable_sort(members.begin(), members.end(), [&songs](int a, int b) {
            const Song &left = songs.at(a);
            const Song &right = songs.at(b);
            return std::tie(left.discNumber, left.trackNumber) < std::tie(right.discNumber, right.trackNumber);
        });
        order += members;
    }
    return order;
}

QList<int> weightedOrder(const QList<Song> &songs, QRandomGenerator &random)
{
    // Weighted sampling without replacement (Efraimidis and Spirakis): the key log(u) / weight with u in (0, 1)
    // sorts the songs so that each song comes first with a chance in proportion to its weight.
    QList<std::pair<double, int>> keys;
    keys.reserve(songs.size());
    for (int i = 0; i < songs.size(); ++i) {
        const double u = 1.0 - random.generateDouble(); // In (0, 1]. The logarithm is then never infinite.
        keys.append({std::log(u) / shuffleWeight(songs.at(i)), i});
    }
    std::sort(keys.begin(), keys.end(), [](const auto &a, const auto &b) {
        return a.first > b.first;
    });
    QList<int> order;
    order.reserve(keys.size());
    for (const auto &key : keys) {
        order.append(key.second);
    }
    return order;
}
} // namespace

double shuffleWeight(const Song &song)
{
    const double liked = 1.0 + std::clamp(song.rating, 0, 5) + (song.isStarred() ? 1.0 : 0.0);
    const double history = 1.0 + std::log2(1.0 + static_cast<double>(std::max<qint64>(song.playCount, 0)));
    return liked / history;
}

QList<int> shuffledOrder(const QList<Song> &songs, PlaybackModes::ShuffleStyle style, QRandomGenerator &random)
{
    switch (style) {
    case PlaybackModes::ShuffleByAlbum:
        return albumOrder(songs, random);
    case PlaybackModes::ShuffleWeighted:
        return weightedOrder(songs, random);
    case PlaybackModes::ShuffleRandom:
        break;
    }
    return randomOrder(songs.size(), random);
}
} // namespace Araeplay
