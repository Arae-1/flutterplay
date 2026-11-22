// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The types of the signals of the Rust object GroupPlayback that come from the group headers: the notice, the suggestion, and three enums.
// The metatype declarations are here, and not in group/groupplayback.h, so that the C++ class and the Rust object share them (a TU can
// include both). The C++ structs stay in place until the C++ group code goes (S32). The makers give Rust a value of each type: Rust cannot
// build a C++ struct or enum by itself.
#include "group/groupguesttransport.h"
#include "group/sessionmessages.h"
#include "group/sessionstate.h"

#include <QMetaType>

#include <cstdint>
#include <memory>

Q_DECLARE_METATYPE(Araeplay::GroupMode)
Q_DECLARE_METATYPE(Araeplay::RepeatMode)
Q_DECLARE_METATYPE(Araeplay::CommandResult)
Q_DECLARE_METATYPE(Araeplay::Notice)
Q_DECLARE_METATYPE(Araeplay::Suggestion)
Q_DECLARE_METATYPE(Araeplay::SuggestionEnd)

namespace Araeplay::Shim
{
/// The enum Error of the guest transport. The alias is a plain name for the bridge of Rust.
using GuestError = GroupGuestTransport::Error;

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
} // namespace Araeplay::Shim
