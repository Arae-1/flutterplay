// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/groupparts.h"

#include "flutterplay_desktop/src/group_browser.cxxqt.h"
#include "flutterplay_desktop/src/group_members_model.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/group_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/group_suggestions_model.cxxqt.h"

#include "ui/shim/groupdata.h"
#include "ui/shim/groupmode.h"

#include <QAbstractItemModel>

// The values of the enums of the Rust object are the values of the C++ enums of the group (the property types of the contract).
static_assert(int(Flutterplay::GroupMode::Equal) == int(Flutterplay::Rust::GroupPlayback::GroupPlaybackGroupMode::Equal));
static_assert(int(Flutterplay::GroupMode::HostControl) == int(Flutterplay::Rust::GroupPlayback::GroupPlaybackGroupMode::HostControl));
static_assert(int(Flutterplay::RepeatMode::Off) == int(Flutterplay::Rust::GroupPlayback::GroupPlaybackRepeatMode::Off));
static_assert(int(Flutterplay::RepeatMode::All) == int(Flutterplay::Rust::GroupPlayback::GroupPlaybackRepeatMode::All));
static_assert(int(Flutterplay::RepeatMode::One) == int(Flutterplay::Rust::GroupPlayback::GroupPlaybackRepeatMode::One));

// A cxx-qt object with Initialize has no constructor with a parent, so the parent is set after the make. Each object takes the updates
// of the core by itself (its Initialize subscribes it).
namespace Flutterplay::Shim
{
QAbstractItemModel *makeGroupMembersModel(Rust::GroupPlayback *parent)
{
    auto *model = new Rust::GroupMembersModel();
    model->setParent(parent);
    return model;
}

QAbstractItemModel *makeGroupQueueModel(Rust::GroupPlayback *parent)
{
    auto *model = new Rust::GroupQueueModel();
    model->setParent(parent);
    return model;
}

QAbstractItemModel *makeGroupSuggestionsModel(Rust::GroupPlayback *parent)
{
    auto *model = new Rust::GroupSuggestionsModel();
    model->setParent(parent);
    return model;
}

Rust::GroupMembersModel *groupMembersModelOf(QAbstractItemModel *model)
{
    return qobject_cast<Rust::GroupMembersModel *>(model);
}

Rust::GroupBrowser *makeGroupBrowser(Rust::GroupPlayback *parent)
{
    auto *browser = new Rust::GroupBrowser();
    browser->setParent(parent);
    return browser;
}
} // namespace Flutterplay::Shim
