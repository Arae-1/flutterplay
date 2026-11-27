// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QImage>
#include <QString>

namespace Flutterplay
{
/// Shows a notification of the desktop, as Notifier uses it. The interface hides the desktop library, so that a test can
/// use a fake sender.
///
/// A notification has no buttons and does not take the focus.
class NotificationSender
{
public:
    enum class Kind {
        Song, ///< A new song plays.
        Error, ///< Something failed.
        GroupMember, ///< A member joined or left the group.
        GroupSuggestion, ///< A member suggested a song, or a suggestion ended.
        GroupNotice, ///< A member used a playback function, the mode changed, or a song cannot play on this device.
        GroupError, ///< The group ended for this device, or a join failed.
    };

    virtual ~NotificationSender() = default;

    /// Show a notification. "cover" can be a null image. A notification of a kind that is still there is replaced by the new one,
    /// so that quick changes do not stack.
    virtual void send(Kind kind, const QString &title, const QString &text, const QImage &cover) = 0;
};
} // namespace Flutterplay
