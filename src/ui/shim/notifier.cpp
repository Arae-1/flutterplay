// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/notifier.h"

#include "ui/shim/notificationsender.h"
#include "ui/shim/windowstate.h"

#include <QGuiApplication>
#include <QImage>
#include <QWindow>

namespace Flutterplay::Shim
{
void notifierSend(NotificationSender *sender, int kind, const QString &title, const QString &text, const std::uint8_t *coverBytes, std::size_t coverLen)
{
    if (!sender) {
        return;
    }
    QImage cover;
    if (coverBytes && coverLen > 0) {
        cover.loadFromData(coverBytes, static_cast<int>(coverLen));
    }
    sender->send(static_cast<NotificationSender::Kind>(kind), title, text, cover);
}

bool notifierWindowIsActive(const WindowState *window)
{
    return window && window->isActive();
}

std::uint64_t focusWindowStatus(bool &visible, bool &minimized)
{
    const QWindow *window = QGuiApplication::focusWindow();
    if (!window) {
        visible = false;
        minimized = false;
        return 0;
    }
    visible = window->isVisible();
    minimized = window->visibility() == QWindow::Minimized;
    return reinterpret_cast<std::uint64_t>(window);
}
} // namespace Flutterplay::Shim
