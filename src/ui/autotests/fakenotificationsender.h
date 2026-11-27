// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A NotificationSender for tests. It shows nothing and records the calls.

#include "ui/shim/notificationsender.h"
#include "ui/shim/windowstate.h"

#include <QList>

namespace Flutterplay::Testing
{
class FakeNotificationSender : public NotificationSender
{
public:
    struct Call {
        Kind kind;
        QString title;
        QString text;
        QImage cover;
    };

    void send(Kind kind, const QString &title, const QString &text, const QImage &cover) override
    {
        calls.append({kind, title, text, cover});
    }

    int count(Kind kind) const
    {
        int result = 0;
        for (const Call &call : calls) {
            result += call.kind == kind ? 1 : 0;
        }
        return result;
    }

    QList<Call> calls;
};

/// A window state that a test sets.
class FakeWindowState : public WindowState
{
public:
    FakeWindowState() = default;
    explicit FakeWindowState(bool isActive)
        : active(isActive)
    {
    }

    bool isActive() const override
    {
        return active;
    }

    bool active = false;
};
} // namespace Flutterplay::Testing
