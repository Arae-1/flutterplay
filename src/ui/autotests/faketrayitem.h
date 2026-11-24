// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A TrayItem for tests. It shows nothing. A test sets the availability and sends the clicks.

#if !defined(ARAEPLAY_UI_RUST) || !ARAEPLAY_UI_RUST
#include "ui/glue/trayitem.h"

#include <QAction>
#include <QMenu>

#include <memory>

namespace Araeplay::Testing
{
class FakeTrayItem : public TrayItem
{
public:
    bool isAvailable() const override
    {
        return m_available;
    }
    void setToolTip(const QString &title, const QString &subTitle) override
    {
        toolTipTitle = title;
        toolTipSubTitle = subTitle;
    }
    void setContextMenu(QMenu *menu) override
    {
        this->menu.reset(menu);
    }

    void setAvailable(bool available)
    {
        if (available != m_available) {
            m_available = available;
            Q_EMIT availableChanged();
        }
    }
    /// The action of the menu with an object name, or nullptr.
    QAction *action(const QString &name) const
    {
        const auto actions = menu->actions();
        for (QAction *action : actions) {
            if (action->objectName() == name) {
                return action;
            }
        }
        return nullptr;
    }

    std::unique_ptr<QMenu> menu;
    QString toolTipTitle;
    QString toolTipSubTitle;

private:
    bool m_available = true;
};
} // namespace Araeplay::Testing
#endif
