// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/windowstate.h"

#include <QGuiApplication>
#include <QWindow>

namespace Araeplay
{
bool WindowActivity::isActive() const
{
    const QWindow *window = QGuiApplication::focusWindow();
    return window && window->isVisible() && window->visibility() != QWindow::Minimized;
}
} // namespace Araeplay
