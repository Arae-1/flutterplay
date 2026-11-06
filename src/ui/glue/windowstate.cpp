// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/windowstate.h"

namespace Araeplay
{
WindowState::~WindowState() = default;

bool WindowActivity::isActive() const
{
    return m_window && m_window->isVisible() && m_window->visibility() != QWindow::Minimized && m_window->isActive();
}
} // namespace Araeplay
