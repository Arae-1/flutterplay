// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/session.h"

#include <QAbstractListModel>
#include <QString>
#include <QVariant>
#include <QVariantMap>

#include <cstdint>

namespace Araeplay::PlayHistoryLink
{
// The Rust model of the play history (crate araeplay_desktop) calls these functions. They are the part of the C++ glue that the model cannot do:
// the session and the library service are C++ objects. The functions go away when the session is in Rust.

/// Make the model read again (it calls its method "reload") each time the session or the library of the session changes.
/// The link replaces an earlier link of the same model. A null session removes the link.
void setSession(QAbstractListModel &model, Session *session);

/// The session of the link, or null when there is none or the session is gone.
Session *session(const QAbstractListModel &model);

/// The database file of the library of the session of the link. Empty when there is none.
QString databasePath(const QAbstractListModel &model);

/// Remove all plays of the history through the writer of the library, and tell the models.
void clearPlays(QAbstractListModel &model);

/// The local date of a time as "yyyy-MM-dd".
QString dayKey(int64_t playedAtMs);

/// The text of a day heading: "Today", "Yesterday", or the date.
QString dayLabel(const QString &dayKey);

/// A Song (see records.h) as a QVariant. The map holds the members of Song under their names.
QVariant songVariant(const QVariantMap &fields);
} // namespace Araeplay::PlayHistoryLink
