// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/shim/windowstate.h"

namespace Araeplay
{
/// The state of the windows of the application: the main window, the mini player, and the settings window. The window that has
/// the focus (QGuiApplication::focusWindow()) decides, so the object needs no list of windows.
class WindowActivity : public WindowState
{
public:
    bool isActive() const override;
};
} // namespace Araeplay
