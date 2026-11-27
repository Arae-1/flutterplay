// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/shortcuts.h"

#include <KLocalizedString>

#include <QKeyCombination>
#include <QKeySequence>
#include <QVariantMap>

namespace Flutterplay::Shim
{
namespace
{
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

QString normalizeSequence(const QString &text)
{
    const QString trimmed = text.trimmed();
    if (trimmed.isEmpty()) {
        return {};
    }
    return QKeySequence::fromString(trimmed, QKeySequence::PortableText).toString(QKeySequence::PortableText);
}

QString keySequenceFromEvent(std::int32_t key, std::int32_t modifiers)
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

QString shortcutLabel(const QString &id)
{
    if (id == QLatin1String("back")) {
        return i18nc("@action", "Back");
    }
    if (id == QLatin1String("home")) {
        return i18nc("@action", "Home");
    }
    if (id == QLatin1String("settings")) {
        return i18nc("@action", "Settings");
    }
    if (id == QLatin1String("sidePanel")) {
        return i18nc("@action", "Side panel");
    }
    if (id == QLatin1String("refresh")) {
        return i18nc("@action", "Refresh");
    }
    if (id == QLatin1String("focusSearch")) {
        return i18nc("@action", "Focus search");
    }
    if (id == QLatin1String("playPause")) {
        return i18nc("@action", "Play/Pause");
    }
    if (id == QLatin1String("next")) {
        return i18nc("@action", "Next song");
    }
    if (id == QLatin1String("previous")) {
        return i18nc("@action", "Previous song");
    }
    if (id == QLatin1String("stop")) {
        return i18nc("@action", "Stop");
    }
    if (id == QLatin1String("volumeUp")) {
        return i18nc("@action", "Volume up");
    }
    if (id == QLatin1String("volumeDown")) {
        return i18nc("@action", "Volume down");
    }
    if (id == QLatin1String("speedUp")) {
        return i18nc("@action", "Speed up");
    }
    if (id == QLatin1String("speedDown")) {
        return i18nc("@action", "Speed down");
    }
    if (id == QLatin1String("miniPlayer")) {
        return i18nc("@action", "Mini player");
    }
    if (id == QLatin1String("sleepTimer")) {
        return i18nc("@action", "Sleep timer");
    }
    return {};
}

QVariant shortcutEntry(const QString &id, const QString &label, const QString &sequence, const QString &defaultSequence, bool isDefault)
{
    QVariantMap item;
    item.insert(QStringLiteral("id"), id);
    item.insert(QStringLiteral("label"), label);
    item.insert(QStringLiteral("sequence"), sequence);
    item.insert(QStringLiteral("defaultSequence"), defaultSequence);
    item.insert(QStringLiteral("isDefault"), isDefault);
    return item;
}
} // namespace Flutterplay::Shim
