// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/globalshortcuts.h"

#include "core/player/playbackcontroller.h"
#include "ui/glue/shortcutregistry.h"
#include "ui/glue/windowactions.h"

#include <KLocalizedString>

#include <QAction>
#include <QDebug>

namespace Araeplay
{
GlobalShortcuts::GlobalShortcuts(std::unique_ptr<ShortcutRegistry> registry, PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_registry(std::move(registry))
    , m_controller(controller)
{
    addAction(QStringLiteral("playPause"), i18nc("@action", "Play/Pause"), [this]() {
        m_controller->togglePlayPause();
    });
    addAction(QStringLiteral("next"), i18nc("@action", "Next Song"), [this]() {
        m_controller->next();
    });
    addAction(QStringLiteral("previous"), i18nc("@action", "Previous Song"), [this]() {
        m_controller->previous();
    });
    addAction(QStringLiteral("stop"), i18nc("@action", "Stop"), [this]() {
        m_controller->stop();
    });
    addAction(QStringLiteral("volumeUp"), i18nc("@action", "Volume Up"), [this]() {
        m_controller->stepVolume(1);
    });
    addAction(QStringLiteral("volumeDown"), i18nc("@action", "Volume Down"), [this]() {
        m_controller->stepVolume(-1);
    });
    addAction(QStringLiteral("speedUp"), i18nc("@action", "Speed Up"), [this]() {
        m_controller->stepSpeed(1);
    });
    addAction(QStringLiteral("speedDown"), i18nc("@action", "Speed Down"), [this]() {
        m_controller->stepSpeed(-1);
    });
    addAction(QStringLiteral("showWindow"), i18nc("@action", "Show araeplay"), [this]() {
        showAndActivate(m_window);
    });
    addAction(QStringLiteral("showMiniPlayer"), i18nc("@action", "Show Mini Player"), [this]() {
        Q_EMIT miniPlayerRequested();
    });
    addAction(QStringLiteral("sleepTimer"), i18nc("@action", "Sleep Timer"), [this]() {
        Q_EMIT sleepTimerRequested();
    });

    if (m_registry->isAvailable()) {
        for (QAction *action : std::as_const(m_actions)) {
            m_registry->registerAction(action);
        }
    } else {
        qInfo() << "The service for global shortcuts is not available. The application runs without global shortcuts.";
    }
}

GlobalShortcuts::~GlobalShortcuts() = default;

void GlobalShortcuts::setWindow(QWindow *window)
{
    m_window = window;
}

QAction *GlobalShortcuts::action(const QString &name) const
{
    for (QAction *action : m_actions) {
        if (action->objectName() == name) {
            return action;
        }
    }
    return nullptr;
}

void GlobalShortcuts::addAction(const QString &name, const QString &text, std::function<void()> command)
{
    auto *action = new QAction(text, this);
    action->setObjectName(name);
    connect(action, &QAction::triggered, this, std::move(command));
    m_actions.append(action);
}
} // namespace Araeplay
