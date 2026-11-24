// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QMetaType>
#include <QObject>
#include <QtGlobal>

namespace Araeplay
{
Q_NAMESPACE

/// Who may change the queue and the transport (DESIGN.md section 6.13).
enum class GroupMode : quint8 {
    /// Every member can do everything.
    Equal = 1,
    /// Only the host does. A member sends suggestions.
    HostControl = 2,
};
Q_ENUM_NS(GroupMode)
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::GroupMode)
