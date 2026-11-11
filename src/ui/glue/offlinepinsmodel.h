// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/offlinestore.h"

#include <QAbstractListModel>
#include <QList>

namespace Araeplay
{
class OfflineController;

/// The list of the pins, for the popup of the downloads.
///
/// One row for each pin. The order is the name without regard to the case, then the kind, then the id. The order never depends on
/// the state, so a row does not move while the user aims at its button.
///
/// A new list of pins changes the model with insert, remove, and change signals. The model never resets, because a reset moves the
/// scroll position and the keyboard focus.
class OfflinePinsModel : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        KindRole = Qt::UserRole + 1,
        ItemIdRole,
        NameRole,
        CoverArtIdRole,
        SongCountRole,
        PlayableCountRole,
        PendingCountRole,
        FailedCountRole,
        MissingCountRole,
        ChangedCountRole,
        BytesRole,
        SizeTextRole,
        ItemStateRole,
        DetailRole,
    };

    explicit OfflinePinsModel(OfflineController *controller);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// Replace the pins. The call keeps the rows that stay, and sends the signals for the rows that changed.
    void setPins(const QList<OfflinePin> &pins);
    /// Read the state and the texts of the rows again. Call it when the state of the downloader changed.
    void refreshStates();

private:
    struct Row {
        OfflinePin pin;
        int state = 0;
        QString detail;
    };

    static bool lessThan(const OfflinePin &left, const OfflinePin &right);
    Row makeRow(const OfflinePin &pin) const;
    /// The roles that differ between two rows.
    static QList<int> changedRoles(const Row &before, const Row &after);

    OfflineController *m_controller;
    QList<Row> m_rows;
};
} // namespace Araeplay
