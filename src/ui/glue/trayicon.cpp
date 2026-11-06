// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/trayicon.h"

#include "core/player/playbackcontroller.h"

#include <KLocalizedString>

#include <QAction>
#include <QIcon>
#include <QMenu>
#include <QWindow>

namespace Araeplay
{
namespace
{
const QString kApplicationName = QStringLiteral("araeplay");
} // namespace

TrayIcon::TrayIcon(std::unique_ptr<TrayItem> item, PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_item(std::move(item))
    , m_controller(controller)
{
    auto *menu = new QMenu();
    const auto add = [this, menu](const QString &name, const QString &icon) {
        auto *action = new QAction(QIcon::fromTheme(icon), QString(), this);
        action->setObjectName(name);
        menu->addAction(action);
        return action;
    };
    m_playPause = add(QStringLiteral("playPause"), QStringLiteral("media-playback-start"));
    m_next = add(QStringLiteral("next"), QStringLiteral("media-skip-forward"));
    m_next->setText(i18nc("@action:inmenu", "Next"));
    m_previous = add(QStringLiteral("previous"), QStringLiteral("media-skip-backward"));
    m_previous->setText(i18nc("@action:inmenu", "Previous"));
    menu->addSeparator();
    m_toggleWindow = add(QStringLiteral("toggleWindow"), QStringLiteral("window"));
    QAction *settings = add(QStringLiteral("settings"), QStringLiteral("configure"));
    settings->setText(i18nc("@action:inmenu", "Settings"));
    QAction *quit = add(QStringLiteral("quit"), QStringLiteral("application-exit"));
    quit->setText(i18nc("@action:inmenu", "Quit"));
    m_item->setContextMenu(menu);

    connect(m_playPause, &QAction::triggered, m_controller, &PlaybackController::togglePlayPause);
    connect(m_next, &QAction::triggered, m_controller, &PlaybackController::next);
    connect(m_previous, &QAction::triggered, m_controller, &PlaybackController::previous);
    connect(m_toggleWindow, &QAction::triggered, this, &TrayIcon::toggleWindow);
    connect(settings, &QAction::triggered, this, &TrayIcon::settingsRequested);
    connect(quit, &QAction::triggered, this, &TrayIcon::quitRequested);

    connect(m_item.get(), &TrayItem::activateRequested, this, &TrayIcon::toggleWindow);
    connect(m_item.get(), &TrayItem::secondaryActivateRequested, m_controller, &PlaybackController::togglePlayPause);
    connect(m_item.get(), &TrayItem::scrollRequested, this, &TrayIcon::scroll);
    connect(m_item.get(), &TrayItem::availableChanged, this, &TrayIcon::handleAvailableChanged);

    for (auto signal : {&PlaybackController::playingChanged, &PlaybackController::currentSongInfoChanged, &PlaybackController::hasNextChanged}) {
        connect(m_controller, signal, this, [this]() {
            updateActions();
            updateToolTip();
        });
    }
    updateActions();
    updateToolTip();
}

TrayIcon::~TrayIcon() = default;

void TrayIcon::setWindow(QWindow *window)
{
    if (m_window) {
        disconnect(m_window, &QWindow::visibilityChanged, this, nullptr);
    }
    m_window = window;
    if (m_window) {
        connect(m_window, &QWindow::visibilityChanged, this, &TrayIcon::updateActions);
    }
    updateActions();
}

bool TrayIcon::isWindowShown() const
{
    return m_window && m_window->isVisible() && m_window->visibility() != QWindow::Minimized;
}

void TrayIcon::showWindow()
{
    if (!m_window) {
        return;
    }
    if (m_window->visibility() == QWindow::Minimized) {
        m_window->showNormal();
    } else {
        m_window->show();
    }
    m_window->raise();
    // A Wayland compositor may refuse to raise a window, so the window also asks for the focus.
    m_window->requestActivate();
}

void TrayIcon::toggleWindow()
{
    if (isWindowShown()) {
        m_window->hide();
    } else {
        showWindow();
    }
}

void TrayIcon::updateActions()
{
    const bool playing = m_controller->isPlaying();
    m_playPause->setText(playing ? i18nc("@action:inmenu", "Pause") : i18nc("@action:inmenu", "Play"));
    m_playPause->setIcon(QIcon::fromTheme(playing ? QStringLiteral("media-playback-pause") : QStringLiteral("media-playback-start")));
    m_playPause->setEnabled(m_controller->hasSong());
    m_next->setEnabled(m_controller->hasNext());
    m_previous->setEnabled(m_controller->hasSong());
    m_toggleWindow->setText(isWindowShown() ? i18nc("@action:inmenu", "Hide araeplay") : i18nc("@action:inmenu", "Show araeplay"));
    m_toggleWindow->setEnabled(m_window != nullptr);
}

void TrayIcon::updateToolTip()
{
    if (!m_controller->hasSong()) {
        m_item->setToolTip(kApplicationName, QString());
        return;
    }
    const Song song = m_controller->currentSongVariant().value<Song>();
    const QString state = m_controller->isPlaying() ? i18nc("@info:tooltip playback state", "Playing") : i18nc("@info:tooltip playback state", "Paused");
    const QString details = song.artistName.isEmpty() ? state : i18nc("@info:tooltip artist and playback state", "%1 · %2", song.artistName, state);
    m_item->setToolTip(song.title, details);
}

void TrayIcon::scroll(int delta)
{
    if (delta != 0) {
        m_controller->setVolume(m_controller->volume() + (delta > 0 ? kVolumeStep : -kVolumeStep));
    }
}

void TrayIcon::handleAvailableChanged()
{
    if (!isAvailable() && !isWindowShown()) {
        showWindow();
    }
    Q_EMIT availableChanged();
}
} // namespace Araeplay
