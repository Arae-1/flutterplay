// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The QObject of the sort menus for QML (QML name SortOptions). It is a thin shim: the Qt types are converted here, and the rules are
// the Rust functions of the crate flutterplay_desktop (module sort_options). The shim holds no rules. Its signatures are those of the C++
// class Flutterplay::SortOptions (src/ui/glue/sortoptions.h), so the contract (SortOptions.json) is the same. The class is compiled
// by the crate flutterplay_desktop (build.rs), because it calls the functions that cxx writes.
#include "ui/shim/sortspec.h"

#include <QObject>
#include <QString>
#include <QStringList>

namespace Flutterplay::Rust
{
class SortOptions : public QObject
{
    Q_OBJECT

public:
    explicit SortOptions(QObject *parent = nullptr);

    /// The fields of the menu of a context, in the order of the menu.
    Q_INVOKABLE static QStringList fields(const QString &context);
    /// The text of a field in the menu of a context (the field "order" has a text for each context).
    Q_INVOKABLE static QString label(const QString &context, const QString &field);
    /// The kind of list of a context: "albums", "artists", "songs", or "playlists".
    Q_INVOKABLE static QString listName(const QString &context);
    /// The order that a list shows: the saved order when its field fits the context, else the default order.
    Q_INVOKABLE static SortSpec effective(const QString &context, const SortSpec &saved);
    /// A sort order for a field and a direction.
    Q_INVOKABLE static SortSpec make(const QString &field, bool descending);
};
} // namespace Flutterplay::Rust
