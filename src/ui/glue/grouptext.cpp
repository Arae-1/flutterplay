// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/grouptext.h"

#include "group/groupguesttransport.h"
#include "group/sessionmessages.h"
#include "group/sessionstate.h"

#include <KLocalizedString>

namespace Araeplay
{
GroupText::GroupText(QObject *parent)
    : QObject(parent)
{
}

QString GroupText::error(int reason)
{
    switch (static_cast<GroupGuestTransport::Error>(reason)) {
    case GroupGuestTransport::Error::None:
        return {};
    case GroupGuestTransport::Error::WrongKey:
        return i18nc("@info group error", "The join key is not correct.");
    case GroupGuestTransport::Error::HostFull:
        return i18nc("@info group error", "The group is full.");
    case GroupGuestTransport::Error::Kicked:
        return i18nc("@info group error", "The host removed you from the group.");
    case GroupGuestTransport::Error::SessionEnded:
        return i18nc("@info group error", "The host ended the group.");
    case GroupGuestTransport::Error::ConnectionLost:
        return i18nc("@info group error", "The connection to the group was lost.");
    case GroupGuestTransport::Error::HandshakeTimeout:
        return i18nc("@info group error", "The host did not answer in time.");
    case GroupGuestTransport::Error::VersionMismatch:
        return i18nc("@info group error", "The host uses a version of the group protocol that this app does not support.");
    case GroupGuestTransport::Error::HostBusy:
        return i18nc("@info group error", "The host is busy with another member. Try again in a moment.");
    case GroupGuestTransport::Error::JoinClosed:
        return i18nc("@info group error", "The host does not accept new members.");
    case GroupGuestTransport::Error::HandshakeFailed:
        return i18nc("@info group error", "The connection to the host failed.");
    }
    return {};
}

QString GroupText::mode(int mode)
{
    switch (static_cast<GroupMode>(mode)) {
    case GroupMode::Equal:
        return i18nc("@item:inlistbox group mode", "Everyone controls");
    case GroupMode::HostControl:
        return i18nc("@item:inlistbox group mode", "Host controls, others suggest");
    }
    return {};
}

QString GroupText::refusal(int result, const QString &winnerName)
{
    const QString other = winnerName.isEmpty() ? i18nc("@info a group member whose name is not known", "Another member") : winnerName;
    switch (static_cast<CommandResult>(result)) {
    case CommandResult::Ok:
        return {};
    case CommandResult::NotAllowed:
        return i18nc("@info group command refused", "Only the host controls this group.");
    case CommandResult::ItemGone:
        return i18nc("@info group command refused", "The song is not in the queue any more.");
    case CommandResult::SuggestionGone:
        return i18nc("@info group command refused", "The suggestion is gone.");
    case CommandResult::NotOwner:
        return i18nc("@info group command refused", "You can withdraw only your own suggestions.");
    case CommandResult::Invalid:
        return i18nc("@info group command refused", "The group does not accept this command.");
    case CommandResult::LimitReached:
        return i18nc("@info group command refused", "The queue or the list of suggestions is full.");
    case CommandResult::NothingToPlay:
        return i18nc("@info group command refused", "The queue has nothing to play.");
    case CommandResult::WrongMode:
        return i18nc("@info group command refused", "Songs can be suggested only when the host controls the group.");
    case CommandResult::NotMember:
        return i18nc("@info group command refused", "You are not a member of the group.");
    case CommandResult::Stale:
        return i18nc("@info group command refused, %1 is a member name", "%1 changed the playback first.", other);
    case CommandResult::PlayWins:
        return i18nc("@info group command refused, %1 is a member name", "%1 pressed play at the same time.", other);
    case CommandResult::SeekTaken:
        return i18nc("@info group command refused, %1 is a member name", "%1 seeked at the same time.", other);
    }
    return {};
}
} // namespace Araeplay
