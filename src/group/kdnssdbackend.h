// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "testing/discoverybackend.h"

#include <KDNSSD/PublicService>
#include <KDNSSD/ServiceBrowser>

#include <QHash>
#include <QTimer>

#include <memory>

namespace Araeplay
{
/// Publishes a service with KDNSSD (Avahi on Linux).
class KdnssdPublisher : public DiscoveryPublisher
{
    Q_OBJECT

public:
    using DiscoveryPublisher::DiscoveryPublisher;

    void publish(const QString &instanceName, quint16 port, const Discovery::TxtMap &txt) override;
    void setText(const Discovery::TxtMap &txt) override;
    void stop() override;

private:
    std::unique_ptr<KDNSSD::PublicService> m_service;
};

/// Browses and resolves services with KDNSSD (Avahi on Linux).
class KdnssdBrowserBackend : public DiscoveryBrowserBackend
{
    Q_OBJECT

public:
    /// KDNSSD reports no change of the TXT entries of a service. The backend resolves each known
    /// service again after this time.
    static constexpr int refreshIntervalMs = 3000;

    explicit KdnssdBrowserBackend(QObject *parent = nullptr);
    ~KdnssdBrowserBackend() override;

    /// Return true when KDNSSD has a working mDNS service on this system.
    static bool isAvailable();

    bool start() override;
    void stop() override;

private:
    void resolve(const KDNSSD::RemoteService::Ptr &service);
    void onResolved(const QString &key, bool success);
    void refresh();

    std::unique_ptr<KDNSSD::ServiceBrowser> m_browser;
    /// The resolved services, by key.
    QHash<QString, KDNSSD::RemoteService::Ptr> m_services;
    /// The service objects that wait for a result of the resolve. A new request for a key replaces the old one.
    QHash<QString, KDNSSD::RemoteService::Ptr> m_pending;
    QTimer *m_refreshTimer = nullptr;
};
} // namespace Araeplay
