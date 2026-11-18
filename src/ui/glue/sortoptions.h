// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/sortspec.h"

#include <QObject>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// The sort orders of the lists for the QML pages. A page names its context (see sortContextName()), and the functions tell the
/// fields of the menu, the texts, and the order that applies. All rules are in sortspec.h. A name that is not a context gives an empty answer.
class SortOptions : public QObject
{
    Q_OBJECT

public:
    explicit SortOptions(QObject *parent = nullptr);

    /// The fields of the menu of a context, in the order of the menu.
    Q_INVOKABLE static QStringList fields(const QString &context);
    /// The text of a field in the menu of a context (the field "order" has a text for each context).
    Q_INVOKABLE static QString label(const QString &context, const QString &field);
    /// The kind of list of a context: "albums", "artists", "songs", or "playlists". The saved order is the property "<kind>Sort" of AppSettings.
    Q_INVOKABLE static QString listName(const QString &context);
    /// The order that a list shows: the saved order when its field fits the context, else the default order.
    Q_INVOKABLE static SortSpec effective(const QString &context, const SortSpec &saved);
    /// A sort order for a field and a direction.
    Q_INVOKABLE static SortSpec make(const QString &field, bool descending);
};
} // namespace Araeplay
