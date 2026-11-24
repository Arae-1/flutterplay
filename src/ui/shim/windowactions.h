// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

class QWindow;

namespace Araeplay
{
/// Show a window, raise it, and ask for the focus. A minimized window comes back. The call does nothing for a null pointer.
/// The tray and the global shortcuts use this function to show the main window.
void showAndActivate(QWindow *window);
} // namespace Araeplay
