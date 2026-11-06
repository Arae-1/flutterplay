// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A ShortcutRegistry for tests. It registers nothing at a service. A test reads the list of the registered actions.

#include "ui/glue/shortcutregistry.h"

#include <QList>

namespace Araeplay::Testing
{
class FakeShortcutRegistry : public ShortcutRegistry
{
public:
    explicit FakeShortcutRegistry(bool available = true)
        : m_available(available)
    {
    }
    bool isAvailable() const override
    {
        return m_available;
    }
    void registerAction(QAction *action) override
    {
        registered.append(action);
    }

    QList<QAction *> registered;

private:
    bool m_available;
};
} // namespace Araeplay::Testing
