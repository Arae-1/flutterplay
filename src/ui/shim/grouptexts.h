// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object GroupText (the msgids of ui/glue/grouptext.cpp, the same contexts). The numbers are the values of
// GroupGuestTransport::Error, GroupMode, and CommandResult, as QML gets them.

#include <QString>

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
} // namespace Araeplay::Shim
