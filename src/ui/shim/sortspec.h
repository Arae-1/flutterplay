// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ value type sortSpec (QML name) is plain data.
// This header is the entry of the Rust objects to that struct. The Rust mirror (crate flutterplay_desktop, module sort_spec) has the
// layout that the asserts below check: a QString, then a bool.
#include <QMetaType>
#include <QObject>
#include <QString>

#include <cstddef>
#include <type_traits>

namespace Flutterplay
{
/// A sort order of a list: a field name and a direction. C++ and QML share this type.
/// An empty field means "the default order". An unknown field also gives the default order of the list.
/// The ascending order is the natural order of the field: A to Z, small to large, old to new.
/// The items that have no value (a year of 0, no date) come last in both directions.
/// Items that are equal in the field keep a fixed order, so a list never changes order between two reads.
struct SortSpec {
    Q_GADGET
    Q_PROPERTY(QString field MEMBER field)
    Q_PROPERTY(bool descending MEMBER descending)

public:
    QString field;
    bool descending = false;

    bool isEmpty() const
    {
        return field.isEmpty();
    }

    friend bool operator==(const SortSpec &, const SortSpec &) = default;
};
} // namespace Flutterplay

Q_DECLARE_METATYPE(Flutterplay::SortSpec)

namespace Flutterplay::Shim
{
static_assert(std::is_standard_layout_v<SortSpec>);
static_assert(offsetof(SortSpec, descending) == sizeof(QString));
static_assert(sizeof(SortSpec) == sizeof(QString) + alignof(QString));
} // namespace Flutterplay::Shim
