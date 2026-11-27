// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QHostAddress>
#include <QList>
#include <QMap>
#include <QObject>
#include <QString>

namespace Flutterplay
{
namespace Discovery
{
using TxtMap = QMap<QString, QByteArray>;
} // namespace Discovery
/// A service that a browser backend found and resolved.
struct DiscoveredService {
    /// A key that is unique for the service on the network. A removal uses the same key.
    QString key;
    QString hostName;
    QList<QHostAddress> addresses;
    quint16 port = 0;
    Discovery::TxtMap txt;

    bool operator==(const DiscoveredService &other) const = default;
};

/// Publishes one service on the network.
class DiscoveryPublisher : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;
    ~DiscoveryPublisher() override;

    /// Publish the service, or publish it again with the new data. The result comes with `published`.
    virtual void publish(const QString &instanceName, quint16 port, const Discovery::TxtMap &txt) = 0;
    /// Change the TXT entries of a service that is published.
    virtual void setText(const Discovery::TxtMap &txt) = 0;
    /// Remove the service from the network.
    virtual void stop() = 0;

Q_SIGNALS:
    void published(bool success);
};

/// Finds services of the type `_flutterplay._tcp` and resolves them.
class DiscoveryBrowserBackend : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;
    ~DiscoveryBrowserBackend() override;

    /// Start to browse. Return false when the system has no mDNS service.
    virtual bool start() = 0;
    virtual void stop() = 0;

Q_SIGNALS:
    /// A service is new, or the data of a known service changed.
    void serviceResolved(const Flutterplay::DiscoveredService &service);
    void serviceRemoved(const QString &key);
};
} // namespace Flutterplay
