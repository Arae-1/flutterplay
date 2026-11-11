// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/groupnotifier.h"

#include "group/groupplayback.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/grouptext.h"
#include "ui/glue/windowstate.h"

namespace Araeplay
{
using Kind = NotificationSender::Kind;

GroupNotifier::GroupNotifier(GroupPlayback *group,
                             const AppSettings *settings,
                             const WindowState *window,
                             std::unique_ptr<NotificationSender> sender,
                             QObject *parent)
    : QObject(parent)
    , m_group(group)
    , m_settings(settings)
    , m_window(window)
    , m_sender(std::move(sender))
{
    connect(group, &GroupPlayback::memberJoined, this, [this](const QString &name) {
        report(Kind::GroupMember, GroupText::memberJoined(name));
    });
    connect(group, &GroupPlayback::memberLeft, this, [this](const QString &name) {
        report(Kind::GroupMember, GroupText::memberLeft(name));
    });
    connect(group, &GroupPlayback::suggestionAdded, this, [this](const Suggestion &suggestion) {
        // Only the host decides about suggestions. A member gets the same message, but needs no notification.
        if (m_group->role() == GroupPlayback::Role::Host) {
            report(Kind::GroupSuggestion, GroupText::suggestionAdded(suggestion.memberName, suggestion.song.title));
        }
    });
    connect(group, &GroupPlayback::suggestionResolved, this, [this](const Suggestion &suggestion, SuggestionEnd end) {
        switch (end) {
        case SuggestionEnd::Accepted:
            report(Kind::GroupSuggestion, GroupText::suggestionAccepted(suggestion.song.title));
            break;
        case SuggestionEnd::Rejected:
            report(Kind::GroupSuggestion, GroupText::suggestionRejected(suggestion.song.title));
            break;
        case SuggestionEnd::Withdrawn:
            break; // The user did this.
        }
    });
    connect(group, &GroupPlayback::notice, this, [this](const Notice &notice) {
        report(Kind::GroupNotice, GroupText::notice(int(notice.action), notice.memberName));
    });
    connect(group, &GroupPlayback::songSkippedLocally, this, [this](const QString &, const QString &title) {
        report(Kind::GroupNotice, GroupText::cannotPlayHere(title));
    });
    connect(group, &GroupPlayback::inGroupChanged, this, [this]() {
        m_knownMode = m_group->inGroup() ? std::optional<int>(int(m_group->mode())) : std::nullopt;
    });
    connect(group, &GroupPlayback::modeChanged, this, &GroupNotifier::handleModeChanged);

    connect(group, &GroupPlayback::commandRefused, this, [this](CommandResult reason, const QString &winnerName) {
        showInWindow(GroupText::refusal(int(reason), winnerName));
    });
    connect(group, &GroupPlayback::unavailable, this, [this]() {
        showInWindow(GroupText::unavailable());
    });
    connect(group, &GroupPlayback::suggested, this, [this]() {
        showInWindow(GroupText::suggestedToGroup());
    });
    connect(group, &GroupPlayback::reconnected, this, [this]() {
        showInWindow(GroupText::reconnected());
    });
    connect(group, &GroupPlayback::sessionEnded, this, [this](GroupGuestTransport::Error reason) {
        reportError(GroupText::error(int(reason)));
    });
    connect(group, &GroupPlayback::joinFailed, this, [this](GroupGuestTransport::Error reason) {
        if (!m_joinDialogOpen) {
            reportError(GroupText::error(int(reason)));
        }
    });
}

GroupNotifier::~GroupNotifier() = default;

void GroupNotifier::setJoinDialogOpen(bool open)
{
    if (m_joinDialogOpen != open) {
        m_joinDialogOpen = open;
        Q_EMIT joinDialogOpenChanged();
    }
}

void GroupNotifier::setInterval(int milliseconds)
{
    m_intervalMs = milliseconds;
    for (auto &[kind, burst] : m_bursts) {
        burst->timer.setInterval(milliseconds);
    }
}

void GroupNotifier::showInWindow(const QString &text)
{
    if (!text.isEmpty()) {
        Q_EMIT message(text);
    }
}

void GroupNotifier::handleModeChanged()
{
    if (!m_group->inGroup() || !m_knownMode) {
        return;
    }
    const int mode = int(m_group->mode());
    if (mode == *m_knownMode) {
        return;
    }
    m_knownMode = mode;
    // The host made the change, so only a member needs the text.
    if (m_group->role() == GroupPlayback::Role::Member) {
        report(Kind::GroupNotice, GroupText::modeSwitched(mode));
    }
}

void GroupNotifier::report(Kind kind, const QString &text)
{
    if (!m_settings->notifyGroupEvents() || text.isEmpty()) {
        return;
    }
    std::unique_ptr<Burst> &slot = m_bursts[kind];
    if (!slot) {
        slot = std::make_unique<Burst>();
        slot->timer.setSingleShot(true);
        slot->timer.setInterval(m_intervalMs);
        connect(&slot->timer, &QTimer::timeout, this, [this, kind]() {
            flush(kind);
        });
    }
    Burst &burst = *slot;
    if (burst.timer.isActive()) {
        ++burst.waiting;
        burst.lastText = text;
        return;
    }
    deliver(kind, text);
    burst.timer.start();
}

void GroupNotifier::flush(Kind kind)
{
    Burst &burst = *m_bursts.at(kind);
    if (burst.waiting == 0) {
        return;
    }
    deliver(kind, burst.waiting == 1 ? burst.lastText : GroupText::moreEvents(burst.waiting));
    burst.waiting = 0;
    burst.timer.start();
}

void GroupNotifier::deliver(Kind kind, const QString &text)
{
    if (m_window->isActive()) {
        showInWindow(text);
    } else {
        m_sender->send(kind, GroupText::notificationTitle(), text, QImage());
    }
}

void GroupNotifier::reportError(const QString &text)
{
    if (!text.isEmpty()) {
        m_sender->send(Kind::GroupError, GroupText::notificationTitle(), text, QImage());
    }
}
} // namespace Araeplay
