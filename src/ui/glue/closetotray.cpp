// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/closetotray.h"

#include "ui/glue/appsettings.h"
#include "ui/glue/trayicon.h"

#include <QCloseEvent>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QWindow>

namespace Araeplay
{
CloseToTray::CloseToTray(QWindow *window, const AppSettings *settings, const TrayIcon *tray, std::function<bool()> needsConfirmation, QObject *parent)
    : QObject(parent)
    , m_window(window)
    , m_settings(settings)
    , m_tray(tray)
    , m_quitOnLastWindowClosed(QGuiApplication::quitOnLastWindowClosed())
    , m_needsConfirmation(std::move(needsConfirmation))
{
    QGuiApplication::setQuitOnLastWindowClosed(false);
    // One filter on the application sees the events of the window and the quit event.
    QCoreApplication::instance()->installEventFilter(this);
}

CloseToTray::~CloseToTray()
{
    QGuiApplication::setQuitOnLastWindowClosed(m_quitOnLastWindowClosed);
}

bool CloseToTray::eventFilter(QObject *watched, QEvent *event)
{
    if (event->type() == QEvent::Quit && watched == QCoreApplication::instance()) {
        m_quitting = true;
    } else if (event->type() == QEvent::Close && watched == m_window && !m_quitting) {
        if (m_settings->closeToTray() && m_tray->isAvailable()) {
            event->ignore();
            m_window->hide();
            return true;
        }
        // The close quits the application. No other window keeps it alive.
        // When the user must confirm the quit, the window stays open for the question.
        const bool confirm = m_needsConfirmation && m_needsConfirmation();
        Q_EMIT quitRequested();
        if (confirm) {
            event->ignore();
            return true;
        }
    }
    return false;
}
} // namespace Araeplay
