// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appshortcuts.h"

#include <KConfigGroup>
#include <KLocalizedString>

#include <QKeyCombination>
#include <QKeySequence>
#include <QVariantMap>

namespace Araeplay
{
namespace
{
const QString kShortcutsGroup = QStringLiteral("Shortcuts");

bool isModifierOnlyKey(int key)
{
    switch (key) {
    case 0:
    case Qt::Key_unknown:
    case Qt::Key_Shift:
    case Qt::Key_Control:
    case Qt::Key_Meta:
    case Qt::Key_Alt:
    case Qt::Key_AltGr:
    case Qt::Key_Super_L:
    case Qt::Key_Super_R:
    case Qt::Key_Hyper_L:
    case Qt::Key_Hyper_R:
    case Qt::Key_CapsLock:
    case Qt::Key_NumLock:
    case Qt::Key_ScrollLock:
    case Qt::Key_Mode_switch:
        return true;
    default:
        return false;
    }
}
} // namespace

AppShortcuts::AppShortcuts(KSharedConfig::Ptr config, QObject *parent)
    : QAbstractListModel(parent)
    , m_config(std::move(config))
{
    m_entries = {
        {QStringLiteral("back"), i18nc("@action", "Back"), QStringLiteral("Alt+Left"), {}},
        {QStringLiteral("home"), i18nc("@action", "Home"), QStringLiteral("Alt+Home"), {}},
        {QStringLiteral("settings"), i18nc("@action", "Settings"), QStringLiteral("Ctrl+,"), {}},
        {QStringLiteral("sidePanel"), i18nc("@action", "Side panel"), QStringLiteral("F9"), {}},
        {QStringLiteral("refresh"), i18nc("@action", "Refresh"), QStringLiteral("F5"), {}},
        {QStringLiteral("focusSearch"), i18nc("@action", "Focus search"), QStringLiteral("Ctrl+F"), {}},
        {QStringLiteral("playPause"), i18nc("@action", "Play/Pause"), {}, {}},
        {QStringLiteral("next"), i18nc("@action", "Next song"), {}, {}},
        {QStringLiteral("previous"), i18nc("@action", "Previous song"), {}, {}},
        {QStringLiteral("stop"), i18nc("@action", "Stop"), {}, {}},
        {QStringLiteral("volumeUp"), i18nc("@action", "Volume up"), {}, {}},
        {QStringLiteral("volumeDown"), i18nc("@action", "Volume down"), {}, {}},
        {QStringLiteral("speedUp"), i18nc("@action", "Speed up"), {}, {}},
        {QStringLiteral("speedDown"), i18nc("@action", "Speed down"), {}, {}},
        {QStringLiteral("miniPlayer"), i18nc("@action", "Mini player"), {}, {}},
        {QStringLiteral("sleepTimer"), i18nc("@action", "Sleep timer"), {}, {}},
    };

    const KConfigGroup group(m_config, kShortcutsGroup);
    for (Entry &entry : m_entries) {
        if (group.hasKey(entry.id)) {
            entry.sequence = normalizeSequence(group.readEntry(entry.id, QString()));
        } else {
            entry.sequence = entry.defaultSequence;
        }
    }
}

AppShortcuts::~AppShortcuts() = default;

int AppShortcuts::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_entries.size());
}

QVariant AppShortcuts::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() < 0 || index.row() >= m_entries.size()) {
        return {};
    }
    const Entry &entry = m_entries.at(index.row());
    switch (role) {
    case IdRole:
        return entry.id;
    case LabelRole:
        return entry.label;
    case SequenceRole:
        return entry.sequence;
    case DefaultSequenceRole:
        return entry.defaultSequence;
    case IsDefaultRole:
        return entry.sequence == entry.defaultSequence;
    default:
        return {};
    }
}

QHash<int, QByteArray> AppShortcuts::roleNames() const
{
    return {
        {IdRole, "id"},
        {LabelRole, "label"},
        {SequenceRole, "sequence"},
        {DefaultSequenceRole, "defaultSequence"},
        {IsDefaultRole, "isDefault"},
    };
}

QVariantList AppShortcuts::entries() const
{
    QVariantList list;
    list.reserve(m_entries.size());
    for (const Entry &entry : m_entries) {
        QVariantMap item;
        item.insert(QStringLiteral("id"), entry.id);
        item.insert(QStringLiteral("label"), entry.label);
        item.insert(QStringLiteral("sequence"), entry.sequence);
        item.insert(QStringLiteral("defaultSequence"), entry.defaultSequence);
        item.insert(QStringLiteral("isDefault"), entry.sequence == entry.defaultSequence);
        list.append(item);
    }
    return list;
}

QString AppShortcuts::sequence(const QString &id) const
{
    const int row = indexOf(id);
    return row >= 0 ? m_entries.at(row).sequence : QString();
}

QString AppShortcuts::defaultSequence(const QString &id) const
{
    const int row = indexOf(id);
    return row >= 0 ? m_entries.at(row).defaultSequence : QString();
}

bool AppShortcuts::setShortcut(const QString &id, const QString &sequence)
{
    const int targetRow = indexOf(id);
    if (targetRow < 0) {
        return false;
    }

    const QString normalized = normalizeSequence(sequence);
    bool conflictCleared = false;
    bool changed = false;

    if (!normalized.isEmpty()) {
        for (int row = 0; row < m_entries.size(); ++row) {
            if (row == targetRow) {
                continue;
            }
            Entry &other = m_entries[row];
            if (other.sequence == normalized) {
                other.sequence.clear();
                writeEntry(other);
                const QModelIndex idx = index(row);
                Q_EMIT dataChanged(idx, idx, {SequenceRole, IsDefaultRole});
                conflictCleared = true;
                changed = true;
            }
        }
    }

    Entry &target = m_entries[targetRow];
    if (target.sequence != normalized) {
        target.sequence = normalized;
        writeEntry(target);
        const QModelIndex idx = index(targetRow);
        Q_EMIT dataChanged(idx, idx, {SequenceRole, IsDefaultRole});
        changed = true;
    }

    if (changed) {
        m_config->sync();
        Q_EMIT shortcutsChanged();
        Q_EMIT entriesChanged();
    }
    return conflictCleared;
}

void AppShortcuts::resetShortcut(const QString &id)
{
    const int row = indexOf(id);
    if (row < 0) {
        return;
    }
    setShortcut(id, m_entries.at(row).defaultSequence);
}

void AppShortcuts::resetAll()
{
    bool changed = false;
    KConfigGroup group(m_config, kShortcutsGroup);
    for (int row = 0; row < m_entries.size(); ++row) {
        Entry &entry = m_entries[row];
        group.deleteEntry(entry.id);
        if (entry.sequence != entry.defaultSequence) {
            entry.sequence = entry.defaultSequence;
            const QModelIndex idx = index(row);
            Q_EMIT dataChanged(idx, idx, {SequenceRole, IsDefaultRole});
            changed = true;
        }
    }
    m_config->sync();
    if (changed) {
        Q_EMIT shortcutsChanged();
        Q_EMIT entriesChanged();
    }
}

QString AppShortcuts::keySequenceFromEvent(int key, int modifiers)
{
    if (isModifierOnlyKey(key)) {
        return {};
    }
    if (key == Qt::Key_Backtab) {
        key = Qt::Key_Tab;
    }
    const Qt::KeyboardModifiers cleanModifiers =
        static_cast<Qt::KeyboardModifiers>(modifiers) & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier);
    const QKeyCombination combo(cleanModifiers, static_cast<Qt::Key>(key));
    return QKeySequence(combo).toString(QKeySequence::PortableText);
}

int AppShortcuts::indexOf(const QString &id) const
{
    for (int row = 0; row < m_entries.size(); ++row) {
        if (m_entries.at(row).id == id) {
            return row;
        }
    }
    return -1;
}

void AppShortcuts::writeEntry(const Entry &entry)
{
    KConfigGroup group(m_config, kShortcutsGroup);
    if (entry.sequence == entry.defaultSequence) {
        group.deleteEntry(entry.id);
    } else {
        group.writeEntry(entry.id, entry.sequence);
    }
}

QString AppShortcuts::normalizeSequence(const QString &sequence)
{
    const QString trimmed = sequence.trimmed();
    if (trimmed.isEmpty()) {
        return {};
    }
    return QKeySequence::fromString(trimmed, QKeySequence::PortableText).toString(QKeySequence::PortableText);
}
} // namespace Araeplay
