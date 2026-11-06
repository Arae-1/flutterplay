// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

class QAction;

namespace Araeplay
{
/// The registry of global shortcuts, as GlobalShortcuts uses it. The interface hides the desktop library, so that a test can
/// use a fake registry.
class ShortcutRegistry
{
public:
    virtual ~ShortcutRegistry();

    /// True when a service for global shortcuts is there.
    virtual bool isAvailable() const = 0;
    /// Make the action a global shortcut. The action has no key by default. The action needs an object name that does not change.
    /// The registry triggers the action when the user presses the key that the user assigned to it.
    virtual void registerAction(QAction *action) = 0;
};
} // namespace Araeplay
