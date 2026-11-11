// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlinepinsmodel.h"

#include "ui/glue/offlinecontroller.h"

#include <KLocalizedString>

#include <QHash>
#include <QSet>

#include <algorithm>

namespace Araeplay
{
namespace
{
QString keyOf(const OfflinePin &pin)
{
    return QString::number(static_cast<int>(pin.kind)) + QLatin1Char('/') + pin.itemId;
}

QString kindLabel(PinKind kind)
{
    switch (kind) {
    case PinKind::Album:
        return i18nc("@item kind of a downloaded item", "Album");
    case PinKind::Playlist:
        return i18nc("@item kind of a downloaded item", "Playlist");
    case PinKind::Song:
        break;
    }
    return i18nc("@item kind of a downloaded item", "Song");
}
} // namespace

OfflinePinsModel::OfflinePinsModel(OfflineController *controller)
    : QAbstractListModel(controller)
    , m_controller(controller)
{
}

int OfflinePinsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_rows.size());
}

QVariant OfflinePinsModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_rows.size()) {
        return {};
    }
    const Row &row = m_rows.at(index.row());
    switch (role) {
    case KindRole:
        return static_cast<int>(row.pin.kind);
    case ItemIdRole:
        return row.pin.itemId;
    case NameRole:
        return row.pin.name;
    case CoverArtIdRole:
        return row.pin.coverArtId;
    case SongCountRole:
        return row.pin.songCount;
    case PlayableCountRole:
        return row.pin.playableCount;
    case PendingCountRole:
        return row.pin.pendingCount;
    case FailedCountRole:
        return row.pin.failedCount;
    case MissingCountRole:
        return row.pin.missingCount;
    case ChangedCountRole:
        return row.pin.changedCount;
    case BytesRole:
        return static_cast<double>(row.pin.bytes);
    case SizeTextRole:
        return OfflineController::formatBytes(row.pin.bytes);
    case ItemStateRole:
        return row.state;
    case DetailRole:
        return row.detail;
    default:
        break;
    }
    return {};
}

QHash<int, QByteArray> OfflinePinsModel::roleNames() const
{
    return {
        {KindRole, "kind"},
        {ItemIdRole, "itemId"},
        {NameRole, "name"},
        {CoverArtIdRole, "coverArtId"},
        {SongCountRole, "songCount"},
        {PlayableCountRole, "playableCount"},
        {PendingCountRole, "pendingCount"},
        {FailedCountRole, "failedCount"},
        {MissingCountRole, "missingCount"},
        {ChangedCountRole, "changedCount"},
        {BytesRole, "bytes"},
        {SizeTextRole, "sizeText"},
        {ItemStateRole, "itemState"},
        {DetailRole, "detail"},
    };
}

bool OfflinePinsModel::lessThan(const OfflinePin &left, const OfflinePin &right)
{
    const int byName = QString::compare(left.name, right.name, Qt::CaseInsensitive);
    if (byName != 0) {
        return byName < 0;
    }
    if (left.kind != right.kind) {
        return static_cast<int>(left.kind) < static_cast<int>(right.kind);
    }
    return left.itemId < right.itemId;
}

OfflinePinsModel::Row OfflinePinsModel::makeRow(const OfflinePin &pin) const
{
    Row row;
    row.pin = pin;
    const OfflineController::ItemState state = m_controller->stateOfPin(pin);
    row.state = state;

    QStringList parts{kindLabel(pin.kind)};
    if (pin.kind == PinKind::Song) {
        parts.append(state == OfflineController::Ready ? OfflineController::formatBytes(pin.bytes) : m_controller->stateText(state, pin.itemId));
    } else if (pin.playableCount == pin.songCount) {
        parts.append(i18ncp("@info", "%1 song", "%1 songs", pin.songCount));
        parts.append(OfflineController::formatBytes(pin.bytes));
    } else {
        // The plural form follows the first number, which is the number of all songs.
        parts.append(i18ncp("@info ready songs of all songs", "%2 of %1 song", "%2 of %1 songs", pin.songCount, pin.playableCount));
    }
    if (pin.failedCount > 0) {
        parts.append(i18nc("@info", "%1 failed", pin.failedCount));
    }
    if (pin.missingCount > 0) {
        parts.append(i18nc("@info", "%1 not on the server any more", pin.missingCount));
    }
    row.detail = parts.join(QStringLiteral(" · "));
    return row;
}

QList<int> OfflinePinsModel::changedRoles(const Row &before, const Row &after)
{
    QList<int> roles;
    const OfflinePin &a = before.pin;
    const OfflinePin &b = after.pin;
    if (a.name != b.name) {
        roles.append(NameRole);
    }
    if (a.coverArtId != b.coverArtId) {
        roles.append(CoverArtIdRole);
    }
    if (a.songCount != b.songCount) {
        roles.append(SongCountRole);
    }
    if (a.playableCount != b.playableCount) {
        roles.append(PlayableCountRole);
    }
    if (a.pendingCount != b.pendingCount) {
        roles.append(PendingCountRole);
    }
    if (a.failedCount != b.failedCount) {
        roles.append(FailedCountRole);
    }
    if (a.missingCount != b.missingCount) {
        roles.append(MissingCountRole);
    }
    if (a.changedCount != b.changedCount) {
        roles.append(ChangedCountRole);
    }
    if (a.bytes != b.bytes) {
        roles.append(BytesRole);
        roles.append(SizeTextRole);
    }
    if (before.state != after.state) {
        roles.append(ItemStateRole);
    }
    if (before.detail != after.detail) {
        roles.append(DetailRole);
    }
    return roles;
}

void OfflinePinsModel::setPins(const QList<OfflinePin> &pins)
{
    QList<OfflinePin> sorted = pins;
    std::sort(sorted.begin(), sorted.end(), &OfflinePinsModel::lessThan);

    // The rows of pins that are gone leave first.
    QSet<QString> keep;
    for (const OfflinePin &pin : sorted) {
        keep.insert(keyOf(pin));
    }
    for (int i = static_cast<int>(m_rows.size()) - 1; i >= 0; --i) {
        if (!keep.contains(keyOf(m_rows.at(i).pin))) {
            beginRemoveRows({}, i, i);
            m_rows.removeAt(i);
            endRemoveRows();
        }
    }

    for (int i = 0; i < sorted.size(); ++i) {
        const QString key = keyOf(sorted.at(i));
        if (i < m_rows.size() && keyOf(m_rows.at(i).pin) == key) {
            const Row row = makeRow(sorted.at(i));
            const QList<int> roles = changedRoles(m_rows.at(i), row);
            if (!roles.isEmpty()) {
                m_rows[i] = row;
                Q_EMIT dataChanged(index(i), index(i), roles);
            }
            continue;
        }
        // A pin with another name has another place: its old row leaves and a new row comes.
        for (int j = i + 1; j < m_rows.size(); ++j) {
            if (keyOf(m_rows.at(j).pin) == key) {
                beginRemoveRows({}, j, j);
                m_rows.removeAt(j);
                endRemoveRows();
                break;
            }
        }
        beginInsertRows({}, i, i);
        m_rows.insert(i, makeRow(sorted.at(i)));
        endInsertRows();
    }
}

void OfflinePinsModel::refreshStates()
{
    QList<OfflinePin> pins;
    pins.reserve(m_rows.size());
    for (const Row &row : std::as_const(m_rows)) {
        pins.append(row.pin);
    }
    setPins(pins);
}
} // namespace Araeplay
