// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/kdnssdbackend.h"

#include "group/discoveryrecord.h"

#include <QHostInfo>

namespace Araeplay
{
namespace
{
QString serviceKey(const KDNSSD::ServiceBase &service)
{
    return service.serviceName() + QLatin1Char('|') + service.domain();
}
} // namespace

void KdnssdPublisher::publish(const QString &instanceName, quint16 port, const Discovery::TxtMap &txt)
{
    m_service = std::make_unique<KDNSSD::PublicService>(instanceName, QString::fromLatin1(Discovery::serviceType), port);
    m_service->setTextData(txt);
    connect(m_service.get(), &KDNSSD::PublicService::published, this, &DiscoveryPublisher::published);
    m_service->publishAsync();
}

void KdnssdPublisher::setText(const Discovery::TxtMap &txt)
{
    if (m_service) {
        m_service->setTextData(txt);
    }
}

void KdnssdPublisher::stop()
{
    m_service.reset();
}

KdnssdBrowserBackend::KdnssdBrowserBackend(QObject *parent)
    : DiscoveryBrowserBackend(parent)
    , m_refreshTimer(new QTimer(this))
{
    m_refreshTimer->setInterval(refreshIntervalMs);
    connect(m_refreshTimer, &QTimer::timeout, this, &KdnssdBrowserBackend::refresh);
}

KdnssdBrowserBackend::~KdnssdBrowserBackend() = default;

bool KdnssdBrowserBackend::isAvailable()
{
    return KDNSSD::ServiceBrowser::isAvailable() == KDNSSD::ServiceBrowser::Working;
}

bool KdnssdBrowserBackend::start()
{
    if (m_browser) {
        return true;
    }
    if (!isAvailable()) {
        return false;
    }
    m_browser = std::make_unique<KDNSSD::ServiceBrowser>(QString::fromLatin1(Discovery::serviceType));
    connect(m_browser.get(), &KDNSSD::ServiceBrowser::serviceAdded, this,
            [this](KDNSSD::RemoteService::Ptr service) { resolve(service); });
    connect(m_browser.get(), &KDNSSD::ServiceBrowser::serviceRemoved, this, [this](KDNSSD::RemoteService::Ptr service) {
        const QString key = serviceKey(*service);
        m_pending.remove(key);
        if (m_services.remove(key) > 0) {
            Q_EMIT serviceRemoved(key);
        }
    });
    m_browser->startBrowse();
    m_refreshTimer->start();
    return true;
}

void KdnssdBrowserBackend::stop()
{
    m_refreshTimer->stop();
    m_browser.reset();
    m_pending.clear();
    m_services.clear();
}

void KdnssdBrowserBackend::resolve(const KDNSSD::RemoteService::Ptr &service)
{
    const QString key = serviceKey(*service);
    m_pending.insert(key, service);
    connect(service.data(), &KDNSSD::RemoteService::resolved, this,
            [this, key](bool success) { onResolved(key, success); });
    service->resolveAsync();
}

void KdnssdBrowserBackend::onResolved(const QString &key, bool success)
{
    const auto service = m_pending.take(key);
    if (!service || !success) {
        return;
    }
    m_services.insert(key, service);

    DiscoveredService found;
    found.key = key;
    found.hostName = service->hostName();
    found.port = service->port();
    found.txt = service->textData();
    // The lookup uses the system resolver. It does not block the event loop.
    QHostInfo::lookupHost(found.hostName, this, [this, found](const QHostInfo &info) mutable {
        if (!m_services.contains(found.key)) {
            return;
        }
        found.addresses = info.addresses();
        Q_EMIT serviceResolved(found);
    });
}

void KdnssdBrowserBackend::refresh()
{
    const auto known = m_services;
    for (const auto &service : known) {
        resolve(KDNSSD::RemoteService::Ptr(
            new KDNSSD::RemoteService(service->serviceName(), service->type(), service->domain())));
    }
}
} // namespace Araeplay
