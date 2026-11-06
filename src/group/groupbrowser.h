// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/discoverybackend.h"

#include <QAbstractListModel>
#include <QByteArray>
#include <QList>
#include <QMap>

namespace Araeplay
{
/// A list of the groups that the browser finds on the local network (section 6.3 of DESIGN.md).
/// All calls must come from the thread of the object.
class GroupBrowser : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        GroupNameRole = Qt::UserRole + 1,
        HostNameRole,
        AddressesRole,
        PortRole,
        MemberCountRole,
        ProtocolVersionRole,
        ServerMatchesRole,
        AvailabilityRole,
        JoinableRole,
    };

    /// Why a group can or cannot be joined. The first reason that applies is the value.
    enum class Availability {
        Joinable,
        /// The group uses a version of the discovery format that this app does not know.
        VersionMismatch,
        /// The group uses another server. A member needs the same server as the host.
        OtherServer,
        /// The join window of the host is closed.
        Locked,
    };
    Q_ENUM(Availability)

    /// The browser does not own the backend, but it can be its parent.
    explicit GroupBrowser(DiscoveryBrowserBackend *backend, QObject *parent = nullptr);

    /// Start to browse. Return false when the system has no mDNS service.
    bool start();
    void stop();

    /// The hash of the own server URL. A group with another hash cannot be joined.
    void setServerHash(const QByteArray &hash);
    /// The ID of the group that this app hosts. The model does not show this group.
    void setOwnGroupId(const QByteArray &groupId);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

private:
    struct Entry {
        DiscoveredService service;
        Discovery::GroupRecord record;
    };

    void onServiceResolved(const DiscoveredService &service);
    void onServiceRemoved(const QString &key);
    void removeEntry(const QString &key);
    bool isOwn(const Discovery::GroupRecord &record) const;
    Availability availability(const Entry &entry) const;
    qsizetype indexOf(const QString &key) const;

    DiscoveryBrowserBackend *m_backend;
    QList<Entry> m_entries;
    QByteArray m_serverHash;
    QByteArray m_ownGroupId;
    /// Every service that the backend resolved, also the own one, so a change of the own ID can apply again.
    QMap<QString, DiscoveredService> m_services;
};
} // namespace Araeplay
