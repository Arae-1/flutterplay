// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QPointer>
#include <QWindow>

namespace Araeplay
{
/// Tells whether the user works in a window. Notifier uses this to decide whether a notification is useful.
/// The interface lets a test set the state without a real window.
class WindowState
{
public:
    virtual ~WindowState();

    /// True when the window is on the screen, is not minimized, and has the focus.
    virtual bool isActive() const = 0;
};

/// The state of a QWindow. A window that is not set (or that is deleted) is not active.
class WindowActivity : public WindowState
{
public:
    explicit WindowActivity(QWindow *window = nullptr)
        : m_window(window)
    {
    }

    /// The window must outlive the object, or be set to nullptr before it ends.
    void setWindow(QWindow *window)
    {
        m_window = window;
    }

    bool isActive() const override;

private:
    QPointer<QWindow> m_window;
};
} // namespace Araeplay
