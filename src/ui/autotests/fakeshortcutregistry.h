// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A ShortcutRegistry for tests. It registers nothing at a desktop service. A test inspects the registered actions and shortcuts.

#if !defined(ARAEPLAY_UI_RUST) || !ARAEPLAY_UI_RUST
#include "ui/glue/shortcutregistry.h"

#include <QHash>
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
    QKeySequence shortcut(const QAction *action) const override
    {
        return m_shortcuts.value(action);
    }
    bool setShortcut(QAction *action, const QKeySequence &sequence) override
    {
        if (!m_available || !action) {
            return false;
        }
        if (sequence.isEmpty()) {
            m_shortcuts.remove(action);
        } else {
            m_shortcuts.insert(action, sequence);
        }
        return true;
    }
    void setChangeCallback(ChangeCallback callback) override
    {
        m_callback = std::move(callback);
    }

    /// Simulate an external change of a global shortcut from the desktop service.
    void simulateShortcutChanged(QAction *action, const QKeySequence &sequence)
    {
        if (sequence.isEmpty()) {
            m_shortcuts.remove(action);
        } else {
            m_shortcuts.insert(action, sequence);
        }
        if (m_callback) {
            m_callback(action, sequence);
        }
    }

    QList<QAction *> registered;

private:
    bool m_available;
    QHash<const QAction *, QKeySequence> m_shortcuts;
    ChangeCallback m_callback;
};
} // namespace Araeplay::Testing
#endif
