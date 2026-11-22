// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object GroupText (the msgids of ui/glue/grouptext.cpp, the same contexts). The numbers are the values of
// GroupGuestTransport::Error, GroupMode, and CommandResult, as QML gets them.

#include <QString>

namespace Araeplay
{
class NotificationSender;
class WindowState;
} // namespace Araeplay

namespace Araeplay::Shim
{
/// The text for a value of GroupGuestTransport::Error. Empty for Error::None and for an unknown value.
QString groupErrorText(int reason);
/// The name of a group mode (a value of GroupMode).
QString groupModeText(int mode);
/// The text that a member shows while it joins the group again.
QString groupReconnectingText();
/// The text for a value of CommandResult. An empty winner name gives "Another member". Empty for Ok and for an unknown value.
QString groupRefusalText(int result, const QString &winnerName);
/// The texts of the events of a group (the object GroupNotifier shows them). The number "action" is a value of NoticeAction.
QString groupMemberJoinedText(const QString &name);
QString groupMemberLeftText(const QString &name);
QString groupSuggestionAddedText(const QString &memberName, const QString &title);
QString groupSuggestionAcceptedText(const QString &title);
QString groupSuggestionRejectedText(const QString &title);
QString groupNoticeText(int action, const QString &memberName);
QString groupModeSwitchedText(int mode);
QString groupCannotPlayHereText(const QString &title);
/// The text for the events that came in one burst and that the notifier did not show one by one.
QString groupMoreEventsText(int count);
/// The title of the notifications of a group.
QString groupNotificationTitle();
QString groupReconnectedText();
QString groupSuggestedToGroupText();
QString groupUnavailableText();

/// Call NotificationSender::send without a cover. "kind" is a value of NotificationSender::Kind.
void groupNotificationSend(NotificationSender *sender, int kind, const QString &title, const QString &text);
/// The answer of WindowState::isActive.
bool groupWindowIsActive(const WindowState *window);
} // namespace Araeplay::Shim
