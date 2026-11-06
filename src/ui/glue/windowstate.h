// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace Araeplay
{
/// Tells whether the user works in a window of the application. Notifier uses this to decide whether a notification is useful.
/// The interface lets a test set the state without a real window.
class WindowState
{
public:
    virtual ~WindowState();

    /// True when a window of the application is on the screen, is not minimized, and has the focus.
    virtual bool isActive() const = 0;
};

/// The state of the windows of the application: the main window, the mini player, and the settings window. The window that has
/// the focus (QGuiApplication::focusWindow()) decides, so the object needs no list of windows.
class WindowActivity : public WindowState
{
public:
    bool isActive() const override;
};
} // namespace Araeplay
