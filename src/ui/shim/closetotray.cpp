// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/closetotray.h"

#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/tray.cxxqt.h"

#include <QCloseEvent>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QWindow>

namespace Flutterplay::Shim
{
CloseToTray::CloseToTray(QWindow *window,
                         const Flutterplay::Rust::AppSettings *settings,
                         const Flutterplay::Rust::TrayIcon *tray,
                         std::function<bool()> needsConfirmation,
                         QObject *parent)
    : QObject(parent)
    , m_window(window)
    , m_settings(settings)
    , m_tray(tray)
    , m_quitOnLastWindowClosed(QGuiApplication::quitOnLastWindowClosed())
    , m_needsConfirmation(std::move(needsConfirmation))
    , m_guard(Flutterplay::Rust::new_close_to_tray_guard())
{
    QGuiApplication::setQuitOnLastWindowClosed(false);
    QCoreApplication::instance()->installEventFilter(this);
}

CloseToTray::~CloseToTray()
{
    if (QCoreApplication::instance()) {
        QCoreApplication::instance()->removeEventFilter(this);
    }
    QGuiApplication::setQuitOnLastWindowClosed(m_quitOnLastWindowClosed);
}

bool CloseToTray::eventFilter(QObject *watched, QEvent *event)
{
    if (event->type() == QEvent::Quit && watched == QCoreApplication::instance()) {
        m_guard->begin_quit();
    } else if (event->type() == QEvent::Close) {
        const bool isMainWindow = (watched == m_window);
        const bool closeToTray = isMainWindow && m_settings && m_settings->closeToTrayValue();
        const bool trayAvailable = isMainWindow && m_tray && m_tray->isAvailable();
        const bool confirm = isMainWindow && !m_guard->is_quitting() && !(closeToTray && trayAvailable) && m_needsConfirmation && m_needsConfirmation();
        const Flutterplay::Rust::CloseToTrayDecision decision = m_guard->decide_window_close(isMainWindow, closeToTray, trayAvailable, confirm);
        if (decision.ignore_close) {
            event->ignore();
        }
        if (decision.hide && m_window) {
            m_window->hide();
        }
        if (decision.request_quit) {
            Q_EMIT quitRequested();
        }
        if (decision.ignore_close) {
            return true;
        }
    }
    return false;
}
} // namespace Flutterplay::Shim
