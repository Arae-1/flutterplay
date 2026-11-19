// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QKeySequence>

#include <functional>

class QAction;

namespace Araeplay
{
/// The registry of global shortcuts for GlobalShortcuts.
/// The interface hides the desktop library so that a test can use a fake registry.
class ShortcutRegistry
{
public:
    using ChangeCallback = std::function<void(QAction *, const QKeySequence &)>;

    virtual ~ShortcutRegistry();

    /// Return true when a global shortcut service exists.
    virtual bool isAvailable() const = 0;
    /// Register an action as a global shortcut with no default key.
    virtual void registerAction(QAction *action) = 0;
    /// Return the active global shortcut of action, or an empty sequence.
    virtual QKeySequence shortcut(const QAction *action) const = 0;
    /// Set the active global shortcut of action to sequence. Return true when the request succeeds.
    virtual bool setShortcut(QAction *action, const QKeySequence &sequence) = 0;
    /// Set the callback that runs when the desktop service changes a shortcut of an action.
    virtual void setChangeCallback(ChangeCallback callback) = 0;
};
} // namespace Araeplay
