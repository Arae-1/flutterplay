// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupbrowser.h"

namespace Araeplay
{
GroupBrowser::GroupBrowser(DiscoveryBrowserBackend *backend, QObject *parent)
    : QAbstractListModel(parent)
    , m_backend(backend)
{
    connect(m_backend, &DiscoveryBrowserBackend::serviceResolved, this, &GroupBrowser::onServiceResolved);
    connect(m_backend, &DiscoveryBrowserBackend::serviceRemoved, this, &GroupBrowser::onServiceRemoved);
}

bool GroupBrowser::start()
{
    return m_backend->start();
}

void GroupBrowser::stop()
{
    m_backend->stop();
    beginResetModel();
    m_entries.clear();
    m_services.clear();
    endResetModel();
}

void GroupBrowser::setServerHash(const QByteArray &hash)
{
    if (hash == m_serverHash) {
        return;
    }
    m_serverHash = hash;
    if (!m_entries.isEmpty()) {
        Q_EMIT dataChanged(index(0), index(m_entries.size() - 1),
                           {ServerMatchesRole, AvailabilityRole, JoinableRole});
    }
}

void GroupBrowser::setOwnGroupId(const QByteArray &groupId)
{
    if (groupId == m_ownGroupId) {
        return;
    }
    m_ownGroupId = groupId;
    beginResetModel();
    m_entries.clear();
    for (const DiscoveredService &service : std::as_const(m_services)) {
        const auto record = Discovery::fromTxt(service.txt);
        if (record && !isOwn(*record)) {
            m_entries.append({service, *record});
        }
    }
    endResetModel();
}

int GroupBrowser::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_entries.size());
}

QVariant GroupBrowser::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const Entry &entry = m_entries.at(index.row());
    switch (role) {
    case Qt::DisplayRole:
    case GroupNameRole:
        return entry.record.name.isEmpty() ? entry.service.hostName : entry.record.name;
    case HostNameRole:
        return entry.service.hostName;
    case AddressesRole: {
        QStringList addresses;
        for (const QHostAddress &address : entry.service.addresses) {
            addresses.append(address.toString());
        }
        return addresses;
    }
    case PortRole:
        return entry.service.port;
    case MemberCountRole:
        return entry.record.memberCount;
    case ProtocolVersionRole:
        return entry.record.version;
    case ServerMatchesRole:
        return !m_serverHash.isEmpty() && entry.record.serverHash == m_serverHash;
    case AvailabilityRole:
        return QVariant::fromValue(availability(entry));
    case JoinableRole:
        return availability(entry) == Availability::Joinable;
    default:
        return {};
    }
}

QHash<int, QByteArray> GroupBrowser::roleNames() const
{
    auto names = QAbstractListModel::roleNames();
    names.insert(GroupNameRole, "groupName");
    names.insert(HostNameRole, "hostName");
    names.insert(AddressesRole, "addresses");
    names.insert(PortRole, "port");
    names.insert(MemberCountRole, "memberCount");
    names.insert(ProtocolVersionRole, "protocolVersion");
    names.insert(ServerMatchesRole, "serverMatches");
    names.insert(AvailabilityRole, "availability");
    names.insert(JoinableRole, "joinable");
    return names;
}

void GroupBrowser::onServiceResolved(const DiscoveredService &service)
{
    m_services.insert(service.key, service);
    const auto record = Discovery::fromTxt(service.txt);
    if (!record || isOwn(*record)) {
        removeEntry(service.key);
        return;
    }

    const qsizetype row = indexOf(service.key);
    if (row < 0) {
        beginInsertRows({}, static_cast<int>(m_entries.size()), static_cast<int>(m_entries.size()));
        m_entries.append({service, *record});
        endInsertRows();
        return;
    }
    if (m_entries.at(row).service == service) {
        return;
    }
    m_entries[row] = {service, *record};
    Q_EMIT dataChanged(index(static_cast<int>(row)), index(static_cast<int>(row)));
}

void GroupBrowser::onServiceRemoved(const QString &key)
{
    m_services.remove(key);
    removeEntry(key);
}

void GroupBrowser::removeEntry(const QString &key)
{
    const qsizetype row = indexOf(key);
    if (row < 0) {
        return;
    }
    beginRemoveRows({}, static_cast<int>(row), static_cast<int>(row));
    m_entries.removeAt(row);
    endRemoveRows();
}

bool GroupBrowser::isOwn(const Discovery::GroupRecord &record) const
{
    return !m_ownGroupId.isEmpty() && record.groupId == m_ownGroupId;
}

GroupBrowser::Availability GroupBrowser::availability(const Entry &entry) const
{
    if (entry.record.version != Discovery::recordVersion) {
        return Availability::VersionMismatch;
    }
    if (m_serverHash.isEmpty() || entry.record.serverHash != m_serverHash) {
        return Availability::OtherServer;
    }
    if (entry.record.locked) {
        return Availability::Locked;
    }
    return Availability::Joinable;
}

qsizetype GroupBrowser::indexOf(const QString &key) const
{
    for (qsizetype i = 0; i < m_entries.size(); ++i) {
        if (m_entries.at(i).service.key == key) {
            return i;
        }
    }
    return -1;
}
} // namespace Araeplay
