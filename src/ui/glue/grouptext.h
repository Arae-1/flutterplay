// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>

namespace Araeplay
{
/// The texts about a group for the user. Every reason that the group logic gives is mapped to its text here, in one place.
/// The reasons come as numbers, because QML gets them as numbers.
class GroupText : public QObject
{
    Q_OBJECT

public:
    explicit GroupText(QObject *parent = nullptr);

    /// The text for a value of GroupGuestTransport::Error: why a join failed or why a group ended for this device.
    /// Empty for Error::None.
    Q_INVOKABLE static QString error(int reason);
    /// The name of a group mode (a value of GroupMode).
    Q_INVOKABLE static QString mode(int mode);
    /// The text that a member shows while it joins the group again after a loss of the connection.
    Q_INVOKABLE static QString reconnecting();
    /// The text for a value of CommandResult: why a command did not work. "winnerName" is the name of the member whose
    /// command won (Stale, PlayWins, SeekTaken). Empty for Ok.
    Q_INVOKABLE static QString refusal(int result, const QString &winnerName);

    /// The texts of the events of a group (GroupNotifier shows them). "action" is a value of NoticeAction.
    static QString memberJoined(const QString &name);
    static QString memberLeft(const QString &name);
    static QString suggestionAdded(const QString &memberName, const QString &title);
    static QString suggestionAccepted(const QString &title);
    static QString suggestionRejected(const QString &title);
    static QString notice(int action, const QString &memberName);
    static QString modeSwitched(int mode);
    static QString cannotPlayHere(const QString &title);
    /// The text for the events that came in one burst and that the notifier did not show one by one.
    static QString moreEvents(int count);
    /// The title of the notifications of a group.
    static QString notificationTitle();
    /// The message after a member joined the group again.
    static QString reconnected();
    /// The message after the songs of the user went to the host as suggestions.
    static QString suggestedToGroup();
    /// The message after a request to host or join a group in the offline mode.
    static QString unavailable();
};
} // namespace Araeplay
