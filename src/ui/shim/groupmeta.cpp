// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/groupmeta.h"

namespace Flutterplay::Shim
{
std::unique_ptr<Notice> makeNotice(const QString &memberName, int action)
{
    auto notice = std::make_unique<Notice>();
    notice->memberName = memberName;
    notice->action = static_cast<NoticeAction>(action);
    return notice;
}

std::unique_ptr<Suggestion> makeSuggestion(std::uint64_t suggestionId,
                                           std::uint32_t memberId,
                                           const QString &memberName,
                                           const QString &songId,
                                           const QString &title,
                                           const QString &artist,
                                           const QString &album)
{
    auto suggestion = std::make_unique<Suggestion>();
    suggestion->suggestionId = suggestionId;
    suggestion->memberId = memberId;
    suggestion->memberName = memberName;
    suggestion->song.songId = songId;
    suggestion->song.title = title;
    suggestion->song.artist = artist;
    suggestion->song.album = album;
    return suggestion;
}

std::unique_ptr<CommandResult> makeCommandResult(int value)
{
    return std::make_unique<CommandResult>(static_cast<CommandResult>(value));
}

std::unique_ptr<SuggestionEnd> makeSuggestionEnd(int value)
{
    return std::make_unique<SuggestionEnd>(static_cast<SuggestionEnd>(value));
}

std::unique_ptr<GuestError> makeGuestError(int value)
{
    return std::make_unique<GuestError>(static_cast<GuestError>(value));
}
} // namespace Flutterplay::Shim
