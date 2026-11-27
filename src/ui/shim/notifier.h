// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Small Qt helpers for the Rust objects Notifier and WindowActivity.
// They hold no logic: they read QGuiApplication::focusWindow() and call test NotificationSender / WindowState pointers.

#include <QString>

#include <cstdint>

namespace Flutterplay
{
class NotificationSender;
class WindowState;
} // namespace Flutterplay

namespace Flutterplay::Shim
{
/// Send one notification through a test NotificationSender. `kind` is a value of NotificationSender::Kind.
void notifierSend(NotificationSender *sender, int kind, const QString &title, const QString &text, const std::uint8_t *coverBytes, std::size_t coverLen);

/// Return the answer of WindowState::isActive for a test WindowState pointer.
bool notifierWindowIsActive(const WindowState *window);

/// Read QGuiApplication::focusWindow(). Return 0 when no window has focus, or a non-zero window identifier otherwise.
std::uint64_t focusWindowStatus(bool &visible, bool &minimized);
} // namespace Flutterplay::Shim
