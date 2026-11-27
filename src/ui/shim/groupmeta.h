// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The types of the signals of the Rust object GroupPlayback: the notice, the suggestion, and four enums.
// The metatype declarations are here, and not in group/groupplayback.h, so that the C++ class and the Rust object share them (a TU can
// include both). The makers give Rust a value of each type: Rust cannot build a C++ struct or enum by itself.
#include "ui/shim/groupdata.h"
#include "ui/shim/groupmode.h"

#include <QMetaType>

#include <cstdint>
#include <memory>

Q_DECLARE_METATYPE(Flutterplay::RepeatMode)
Q_DECLARE_METATYPE(Flutterplay::CommandResult)
Q_DECLARE_METATYPE(Flutterplay::Notice)
Q_DECLARE_METATYPE(Flutterplay::Suggestion)
Q_DECLARE_METATYPE(Flutterplay::SuggestionEnd)

namespace Flutterplay::Shim
{
/// The enum Error of the guest transport. The alias is a plain name for the bridge of Rust.
using GuestError = GroupGuest::Error;

std::unique_ptr<Notice> makeNotice(const QString &memberName, int action);
std::unique_ptr<Suggestion> makeSuggestion(std::uint64_t suggestionId,
                                           std::uint32_t memberId,
                                           const QString &memberName,
                                           const QString &songId,
                                           const QString &title,
                                           const QString &artist,
                                           const QString &album);
/// The enums from their numbers (the values of the C++ enums).
std::unique_ptr<CommandResult> makeCommandResult(int value);
std::unique_ptr<SuggestionEnd> makeSuggestionEnd(int value);
std::unique_ptr<GuestError> makeGuestError(int value);
} // namespace Flutterplay::Shim
