// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace Flutterplay
{
/// Tells whether the user works in a window of the application. Notifier uses this to decide whether a notification is useful.
/// The interface lets a test set the state without a real window.
class WindowState
{
public:
    virtual ~WindowState() = default;

    /// True when a window of the application is on the screen, is not minimized, and has the focus.
    virtual bool isActive() const = 0;
};
} // namespace Flutterplay
