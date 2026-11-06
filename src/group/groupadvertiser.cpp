// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupadvertiser.h"

namespace Araeplay
{
GroupAdvertiser::GroupAdvertiser(DiscoveryPublisher *publisher, QObject *parent)
    : QObject(parent)
    , m_publisher(publisher)
{
    connect(m_publisher, &DiscoveryPublisher::published, this, [this](bool success) {
        if (m_active && !success) {
            m_active = false;
            Q_EMIT errorOccurred(tr("The group cannot be announced on the network."));
        }
    });
}

GroupAdvertiser::~GroupAdvertiser()
{
    stop();
}

bool GroupAdvertiser::start(const Config &config, quint16 port)
{
    stop();
    m_record = {};
    m_record.name = Discovery::sanitizeGroupName(config.groupName);
    m_record.serverHash = config.serverHash;
    m_record.groupId = config.groupId;

    const auto txt = Discovery::toTxt(m_record);
    if (!txt) {
        return false;
    }
    m_active = true;
    const QString instance = QStringLiteral("araeplay-") + QString::fromLatin1(config.groupId.toHex().left(8));
    m_publisher->publish(instance, port, *txt);
    return true;
}

void GroupAdvertiser::stop()
{
    if (!m_active) {
        return;
    }
    m_active = false;
    m_publisher->stop();
}

bool GroupAdvertiser::isActive() const
{
    return m_active;
}

void GroupAdvertiser::setGroupName(const QString &name)
{
    const QString clean = Discovery::sanitizeGroupName(name);
    if (clean == m_record.name) {
        return;
    }
    m_record.name = clean;
    update();
}

void GroupAdvertiser::setMemberCount(int count)
{
    if (count == m_record.memberCount) {
        return;
    }
    m_record.memberCount = count;
    update();
}

void GroupAdvertiser::setLocked(bool locked)
{
    if (locked == m_record.locked) {
        return;
    }
    m_record.locked = locked;
    update();
}

QString GroupAdvertiser::groupName() const
{
    return m_record.name;
}

int GroupAdvertiser::memberCount() const
{
    return m_record.memberCount;
}

void GroupAdvertiser::update()
{
    if (!m_active) {
        return;
    }
    const auto txt = Discovery::toTxt(m_record);
    if (txt) {
        m_publisher->setText(*txt);
    }
}
} // namespace Araeplay
