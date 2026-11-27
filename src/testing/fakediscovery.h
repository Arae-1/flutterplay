// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "testing/discoverybackend.h"

namespace Flutterplay::Testing
{
/// A publisher without a network. It records what the host announces.
class FakePublisher : public DiscoveryPublisher
{
public:
    void publish(const QString &instanceName, quint16 newPort, const Discovery::TxtMap &newTxt) override
    {
        instance = instanceName;
        port = newPort;
        txt = newTxt;
        active = true;
    }
    void setText(const Discovery::TxtMap &newTxt) override
    {
        txt = newTxt;
    }
    void stop() override
    {
        active = false;
    }

    QString instance;
    quint16 port = 0;
    Discovery::TxtMap txt;
    bool active = false;
};

/// A browser backend without a network. The test adds the services.
class FakeBrowserBackend : public DiscoveryBrowserBackend
{
public:
    bool start() override
    {
        running = true;
        return true;
    }
    void stop() override
    {
        running = false;
    }
    void add(const DiscoveredService &service)
    {
        Q_EMIT serviceResolved(service);
    }

    bool running = false;
};
} // namespace Flutterplay::Testing
