// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/groupguesttransport.h"
#include "ui/glue/notificationsender.h"

#include <QObject>
#include <QTimer>

#include <map>
#include <memory>
#include <optional>

namespace Araeplay
{
class AppSettings;
class GroupPlayback;
class WindowState;

/// Shows the events of a group to the user. The texts are in GroupText.
///
/// Where a message goes: when a window of the application is active, the message is a short message in the window (the signal
/// `message()`; the QML shows it as a passive notification, which queues the messages). When no window is active, it is a
/// desktop notification. This is the rule of the song change notification.
///
/// | Event | Text | Desktop notification | In the window |
/// | --- | --- | --- | --- |
/// | member joined or left | GroupText::memberJoined, memberLeft | no window active | window active |
/// | suggestion (host only) | GroupText::suggestionAdded | no window active | window active |
/// | suggestion ended (suggester) | GroupText::suggestionAccepted, suggestionRejected | no window active | window active |
/// | notice of a member | GroupText::notice | no window active | window active |
/// | mode changed (member only) | GroupText::modeSwitched | no window active | window active |
/// | song cannot play here | GroupText::cannotPlayHere | no window active | window active |
/// | command refused | GroupText::refusal | never | always |
/// | host or join in the offline mode | GroupText::unavailable | never | always |
/// | songs went to the host | GroupText::suggestedToGroup | never | always |
/// | group ended, removed, connection lost | GroupText::error | always | never |
/// | join failed | GroupText::error | always, but not while the join dialog shows the error | never |
///
/// The option "Notify about group events" (AppSettings::notifyGroupEvents) turns off the first six rows. It does not turn off the
/// errors, the refusals, and the message after a suggestion: these answer an action of the user or end the group.
///
/// Rate limit: for each kind of event (NotificationSender::Kind), the first message goes out at once. Messages of the same kind
/// in the next interval wait. At the end of the interval, one waiting message goes out as it is, and more than one go out as one
/// message "N more group events". The next interval starts then. The errors are not limited.
class GroupNotifier : public QObject
{
    Q_OBJECT
    /// True while the join dialog is open. The dialog shows a failed join itself, so the notifier does not add a notification.
    Q_PROPERTY(bool joinDialogOpen READ joinDialogOpen WRITE setJoinDialogOpen NOTIFY joinDialogOpenChanged)

public:
    /// The length of the interval of the rate limit.
    static constexpr int kIntervalMs = 1000;

    /// The objects must outlive this object.
    GroupNotifier(GroupPlayback *group,
                  const AppSettings *settings,
                  const WindowState *window,
                  std::unique_ptr<NotificationSender> sender,
                  QObject *parent = nullptr);
    ~GroupNotifier() override;

    bool joinDialogOpen() const
    {
        return m_joinDialogOpen;
    }
    void setJoinDialogOpen(bool open);

    /// Replace the interval of the rate limit. A test uses this.
    void setInterval(int milliseconds);

    /// Show a message in the window, whether a window is active or not. Used for the answers to actions of the user.
    void showInWindow(const QString &text);

Q_SIGNALS:
    /// A short message for the window.
    void message(const QString &text);
    void joinDialogOpenChanged();

private:
    struct Burst {
        QTimer timer;
        int waiting = 0;
        QString lastText;
    };

    /// An event that the option can turn off. Applies the rate limit and the routing.
    void report(NotificationSender::Kind kind, const QString &text);
    void deliver(NotificationSender::Kind kind, const QString &text);
    void flush(NotificationSender::Kind kind);
    /// An error: a desktop notification at all times.
    void reportError(const QString &text);
    void handleModeChanged();

    GroupPlayback *m_group;
    const AppSettings *m_settings;
    const WindowState *m_window;
    std::unique_ptr<NotificationSender> m_sender;
    std::map<NotificationSender::Kind, std::unique_ptr<Burst>> m_bursts;
    int m_intervalMs = kIntervalMs;
    bool m_joinDialogOpen = false;
    std::optional<int> m_knownMode; ///< The mode of the group that the user knows. Empty outside of a group.
};
} // namespace Araeplay
