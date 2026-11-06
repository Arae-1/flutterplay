// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/windowactions.h"

#include <QWindow>

namespace Araeplay
{
void showAndActivate(QWindow *window)
{
    if (!window) {
        return;
    }
    if (window->visibility() == QWindow::Minimized) {
        window->showNormal();
    } else {
        window->show();
    }
    window->raise();
    // A Wayland compositor may refuse to raise a window, so the window also asks for the focus.
    window->requestActivate();
}
} // namespace Araeplay
