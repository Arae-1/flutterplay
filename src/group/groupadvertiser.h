// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/discoveryrecord.h"
#include "testing/discoverybackend.h"

#include <QByteArray>
#include <QObject>
#include <QString>

namespace Araeplay
{
/// Announces an open group on the local network (section 6.3 of DESIGN.md).
/// The announcement has no secret. The join key is never part of it.
/// All calls must come from the thread of the object.
class GroupAdvertiser : public QObject
{
    Q_OBJECT

public:
    struct Config {
        /// The random ID of the group. The browser of the same app uses it to ignore this announcement.
        QByteArray groupId;
        /// The host chooses the name. The advertiser sanitizes it.
        QString groupName;
    };

    /// The advertiser does not own the publisher, but it can be its parent.
    explicit GroupAdvertiser(DiscoveryPublisher *publisher, QObject *parent = nullptr);
    ~GroupAdvertiser() override;

    /// Announce the group on the port of the host transport. Return false when the data does not fit in a
    /// TXT record. A failure of the network comes with `errorOccurred`.
    bool start(const Config &config, quint16 port);
    /// Remove the announcement.
    void stop();
    bool isActive() const;

    void setGroupName(const QString &name);
    void setMemberCount(int count);
    /// Set to true when the join window is closed.
    void setLocked(bool locked);

    QString groupName() const;
    int memberCount() const;

Q_SIGNALS:
    void errorOccurred(const QString &message);

private:
    void update();

    DiscoveryPublisher *m_publisher;
    Discovery::GroupRecord m_record;
    bool m_active = false;
};
} // namespace Araeplay
