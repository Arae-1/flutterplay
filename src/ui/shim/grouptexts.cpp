// SPDX-License-Identifier: GPL-3.0-or-later
// The numbers are the values of GroupGuestTransport::Error, GroupMode, and CommandResult. The shim does not include the group headers,
// because they need Qt WebSockets.
#include "ui/shim/grouptexts.h"

#include "ui/glue/notificationsender.h"
#include "ui/glue/windowstate.h"

#include <KLocalizedString>

namespace Araeplay::Shim
{
QString groupErrorText(int reason)
{
    switch (reason) {
    case 0: // None
        return {};
    case 1: // WrongKey
        return i18nc("@info group error", "The join key is not correct.");
    case 2: // HostFull
        return i18nc("@info group error", "The group is full.");
    case 3: // Kicked
        return i18nc("@info group error", "The host removed you from the group.");
    case 4: // SessionEnded
        return i18nc("@info group error", "The host ended the group.");
    case 5: // ConnectionLost
        return i18nc("@info group error", "The connection to the group was lost.");
    case 6: // HandshakeTimeout
        return i18nc("@info group error", "The host did not answer in time.");
    case 7: // VersionMismatch
        return i18nc("@info group error", "The host uses a version of the group protocol that this app does not support.");
    case 8: // HostBusy
        return i18nc("@info group error", "The host is busy with another member. Try again in a moment.");
    case 9: // JoinClosed
        return i18nc("@info group error", "The host does not accept new members.");
    case 11: // HostUnreachable
        return i18nc("@info group error", "The host could not be reached. Check the address, the port, and the firewall of the host.");
    case 10: // HandshakeFailed
        return i18nc("@info group error", "The connection to the host failed.");
    }
    return {};
}

QString groupModeText(int mode)
{
    switch (mode) {
    case 1: // Equal
        return i18nc("@item:inlistbox group mode", "Everyone controls");
    case 2: // HostControl
        return i18nc("@item:inlistbox group mode", "Host controls, others suggest");
    }
    return {};
}
QString groupRefusalText(int result, const QString &winnerName)
{
    const QString other = winnerName.isEmpty() ? i18nc("@info a group member whose name is not known", "Another member") : winnerName;
    switch (result) {
    case 0: // Ok
        return {};
    case 1: // NotAllowed
        return i18nc("@info group command refused", "Only the host controls this group.");
    case 2: // ItemGone
        return i18nc("@info group command refused", "The song is not in the queue any more.");
    case 3: // SuggestionGone
        return i18nc("@info group command refused", "The suggestion is gone.");
    case 4: // NotOwner
        return i18nc("@info group command refused", "You can withdraw only your own suggestions.");
    case 5: // Invalid
        return i18nc("@info group command refused", "The group does not accept this command.");
    case 6: // LimitReached
        return i18nc("@info group command refused", "The queue or the list of suggestions is full.");
    case 7: // NothingToPlay
        return i18nc("@info group command refused", "The queue has nothing to play.");
    case 8: // WrongMode
        return i18nc("@info group command refused", "Songs can be suggested only when the host controls the group.");
    case 9: // NotMember
        return i18nc("@info group command refused", "You are not a member of the group.");
    case 10: // Stale
        return i18nc("@info group command refused, %1 is a member name", "%1 changed the playback first.", other);
    case 11: // PlayWins
        return i18nc("@info group command refused, %1 is a member name", "%1 pressed play at the same time.", other);
    case 12: // SeekTaken
        return i18nc("@info group command refused, %1 is a member name", "%1 seeked at the same time.", other);
    }
    return {};
}

QString groupReconnectingText()
{
    return i18nc("@info:status", "Reconnecting…");
}

QString groupMemberJoinedText(const QString &name)
{
    return i18nc("@info:status group event, %1 is a member name", "%1 joined the group", name);
}

QString groupMemberLeftText(const QString &name)
{
    return i18nc("@info:status group event, %1 is a member name", "%1 left the group", name);
}

QString groupSuggestionAddedText(const QString &memberName, const QString &title)
{
    return i18nc("@info:status group event, %1 is a member name, %2 is a song title", "%1 suggested %2", memberName, title);
}

QString groupSuggestionAcceptedText(const QString &title)
{
    return i18nc("@info:status group event, %1 is a song title", "%1 was added to the queue", title);
}

QString groupSuggestionRejectedText(const QString &title)
{
    return i18nc("@info:status group event, %1 is a song title", "%1 was not added", title);
}

QString groupNoticeText(int action, const QString &memberName)
{
    switch (action) {
    case 1: // Next
        return i18nc("@info:status group event, %1 is a member name", "%1 skipped the song", memberName);
    case 2: // Previous
        return i18nc("@info:status group event, %1 is a member name", "%1 went back", memberName);
    case 3: // Seek
        return i18nc("@info:status group event, %1 is a member name", "%1 moved the position", memberName);
    case 4: // Pause
        return i18nc("@info:status group event, %1 is a member name", "%1 paused", memberName);
    case 5: // Resume
        return i18nc("@info:status group event, %1 is a member name", "%1 resumed", memberName);
    case 6: // Clear
        return i18nc("@info:status group event, %1 is a member name", "%1 cleared the queue", memberName);
    }
    return {};
}

QString groupModeSwitchedText(int mode)
{
    return i18nc("@info:status group event, %1 is the name of a group mode", "The host switched to %1", groupModeText(mode));
}

QString groupCannotPlayHereText(const QString &title)
{
    return i18nc("@info:status group event, %1 is a song title", "%1 cannot play on this device", title);
}

QString groupMoreEventsText(int count)
{
    return i18ncp("@info:status group events, %1 is a number", "%1 more group event", "%1 more group events", count);
}

QString groupNotificationTitle()
{
    return i18nc("@title:notification", "Group");
}

QString groupReconnectedText()
{
    return i18nc("@info:status", "Connected to the group again.");
}

QString groupSuggestedToGroupText()
{
    return i18nc("@info:status", "Suggested to the group");
}

QString groupUnavailableText()
{
    return i18nc("@info:status", "Listen together is not available in offline mode.");
}

void groupNotificationSend(NotificationSender *sender, int kind, const QString &title, const QString &text)
{
    sender->send(static_cast<NotificationSender::Kind>(kind), title, text, QImage());
}

bool groupWindowIsActive(const WindowState *window)
{
    return window->isActive();
}
} // namespace Araeplay::Shim
