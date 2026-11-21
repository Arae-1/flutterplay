// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ value type sortSpec (QML name) is plain data. The struct is declared once, in core/library/sortspec.h.
// This header is the entry of the Rust objects to that struct. The Rust mirror (crate araeplay_desktop, module sort_spec) has the
// layout that the asserts below check: a QString, then a bool.
#include "core/library/sortspec.h"

#include <cstddef>
#include <type_traits>

namespace Araeplay::Shim
{
static_assert(std::is_standard_layout_v<SortSpec>);
static_assert(offsetof(SortSpec, descending) == sizeof(QString));
static_assert(sizeof(SortSpec) == sizeof(QString) + alignof(QString));
} // namespace Araeplay::Shim
