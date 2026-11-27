// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ parts of the Rust object GroupPlayback. The header only declares them. The makers (groupparts.cpp) are compiled by the crate
// flutterplay_desktop, as the makers of Playback are (playbackparts.cpp).
#include <QObject>

class QAbstractItemModel;

namespace Flutterplay::Rust
{
class GroupPlayback;
class GroupBrowser;
class GroupMembersModel;
} // namespace Flutterplay::Rust

namespace Flutterplay::Shim
{
/// The children of the Rust GroupPlayback. cxx-qt cannot make a QObject from Rust, so Rust calls these makers with its own object as the
/// parent. Each model takes the state of the group from the core by itself. The models are given as QAbstractItemModel, the type of
/// the properties of the contract.
QAbstractItemModel *makeGroupMembersModel(Rust::GroupPlayback *parent);
QAbstractItemModel *makeGroupQueueModel(Rust::GroupPlayback *parent);
QAbstractItemModel *makeGroupSuggestionsModel(Rust::GroupPlayback *parent);
Rust::GroupBrowser *makeGroupBrowser(Rust::GroupPlayback *parent);
/// The members model of the group as its own type, or null when the model is not one. The group object shows the members with it.
Rust::GroupMembersModel *groupMembersModelOf(QAbstractItemModel *model);
} // namespace Flutterplay::Shim
