// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/globalshortcuts.h"

#include "core/player/playbackcontroller.h"
#include "ui/glue/shortcutregistry.h"
#include "ui/glue/windowactions.h"

#include <KLocalizedString>

#include <QAction>
#include <QDebug>
#include <QKeySequence>
#include <QVariantMap>

namespace Araeplay
{
GlobalShortcuts::GlobalShortcuts(std::unique_ptr<ShortcutRegistry> registry, PlaybackController *controller, QObject *parent)
    : QAbstractListModel(parent)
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

    m_sequences.resize(m_actions.size());
    if (m_registry->isAvailable()) {
        for (int row = 0; row < m_actions.size(); ++row) {
            QAction *action = m_actions.at(row);
            m_registry->registerAction(action);
            m_sequences[row] = m_registry->shortcut(action).toString(QKeySequence::PortableText);
        }
        m_registry->setChangeCallback([this](QAction *action, const QKeySequence &sequence) {
            const int row = indexOfAction(action);
            if (row < 0) {
                return;
            }
            const QString text = sequence.toString(QKeySequence::PortableText);
            if (m_sequences.at(row) != text) {
                m_sequences[row] = text;
                const QModelIndex idx = index(row);
                Q_EMIT dataChanged(idx, idx, {SequenceRole});
                Q_EMIT entriesChanged();
            }
        });
    } else {
        qInfo() << "The service for global shortcuts is not available. The application runs without global shortcuts.";
    }
}

GlobalShortcuts::~GlobalShortcuts() = default;

int GlobalShortcuts::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_actions.size());
}

QVariant GlobalShortcuts::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_actions.size()) {
        return {};
    }
    const QAction *action = m_actions.at(index.row());
    switch (role) {
    case IdRole:
        return action->objectName();
    case LabelRole:
        return action->text();
    case SequenceRole:
        return m_sequences.at(index.row());
    default:
        return {};
    }
}

QHash<int, QByteArray> GlobalShortcuts::roleNames() const
{
    return {
        {IdRole, "id"},
        {LabelRole, "label"},
        {SequenceRole, "sequence"},
    };
}

bool GlobalShortcuts::isAvailable() const
{
    return m_registry && m_registry->isAvailable();
}

QVariantList GlobalShortcuts::entries() const
{
    QVariantList list;
    list.reserve(m_actions.size());
    for (int row = 0; row < m_actions.size(); ++row) {
        const QAction *action = m_actions.at(row);
        QVariantMap item;
        item.insert(QStringLiteral("id"), action->objectName());
        item.insert(QStringLiteral("label"), action->text());
        item.insert(QStringLiteral("sequence"), m_sequences.at(row));
        list.append(item);
    }
    return list;
}

QString GlobalShortcuts::sequence(const QString &id) const
{
    const int row = indexOfAction(action(id));
    return row >= 0 ? m_sequences.at(row) : QString();
}

bool GlobalShortcuts::setGlobalShortcut(const QString &id, const QString &sequence)
{
    if (!isAvailable()) {
        return false;
    }
    QAction *target = action(id);
    const int row = indexOfAction(target);
    if (row < 0) {
        return false;
    }
    const QKeySequence parsed = sequence.trimmed().isEmpty() ? QKeySequence() : QKeySequence::fromString(sequence.trimmed(), QKeySequence::PortableText);
    const bool ok = m_registry->setShortcut(target, parsed);
    const QString actual = m_registry->shortcut(target).toString(QKeySequence::PortableText);
    if (m_sequences.at(row) != actual) {
        m_sequences[row] = actual;
        const QModelIndex idx = index(row);
        Q_EMIT dataChanged(idx, idx, {SequenceRole});
        Q_EMIT entriesChanged();
    }
    return ok;
}

void GlobalShortcuts::resetAll()
{
    if (!isAvailable()) {
        return;
    }
    bool changed = false;
    for (int row = 0; row < m_actions.size(); ++row) {
        QAction *target = m_actions.at(row);
        m_registry->setShortcut(target, QKeySequence());
        const QString actual = m_registry->shortcut(target).toString(QKeySequence::PortableText);
        if (m_sequences.at(row) != actual) {
            m_sequences[row] = actual;
            const QModelIndex idx = index(row);
            Q_EMIT dataChanged(idx, idx, {SequenceRole});
            changed = true;
        }
    }
    if (changed) {
        Q_EMIT entriesChanged();
    }
}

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

int GlobalShortcuts::indexOfAction(const QAction *action) const
{
    if (!action) {
        return -1;
    }
    return static_cast<int>(m_actions.indexOf(const_cast<QAction *>(action)));
}
} // namespace Araeplay
