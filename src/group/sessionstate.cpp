// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/sessionstate.h"

#include "group/discoveryrecord.h"

#include <utility>

namespace Araeplay
{
namespace
{
bool fits(const QString &text, int maxChars)
{
    return text.size() <= maxChars;
}
} // namespace

bool SongInfo::isValid() const
{
    return !songId.isEmpty() && fits(songId, SessionLimits::maxSongIdChars) && fits(title, SessionLimits::maxTextChars)
        && fits(artist, SessionLimits::maxTextChars) && fits(album, SessionLimits::maxTextChars) && durationMs >= 0
        && durationMs <= SessionLimits::maxSongDurationMs;
}

qsizetype GroupState::indexOf(quint64 itemId) const
{
    for (qsizetype i = 0; i < queue.size(); ++i) {
        if (queue.at(i).itemId == itemId) {
            return i;
        }
    }
    return -1;
}

const QueueItem *GroupState::find(quint64 itemId) const
{
    const qsizetype index = indexOf(itemId);
    return index < 0 ? nullptr : &queue.at(index);
}

const MemberInfo *GroupState::findMember(quint32 memberId) const
{
    for (const MemberInfo &member : members) {
        if (member.memberId == memberId) {
            return &member;
        }
    }
    return nullptr;
}

bool GroupState::insertAfter(quint64 afterItemId, const QueueItem &item)
{
    qsizetype position = 0;
    if (afterItemId != 0) {
        const qsizetype index = indexOf(afterItemId);
        if (index < 0) {
            return false;
        }
        position = index + 1;
    }
    queue.insert(position, item);
    return true;
}

bool GroupState::remove(quint64 itemId)
{
    const qsizetype index = indexOf(itemId);
    if (index < 0) {
        return false;
    }
    queue.removeAt(index);
    return true;
}

bool GroupState::moveAfter(quint64 itemId, quint64 afterItemId)
{
    const qsizetype from = indexOf(itemId);
    if (from < 0 || (afterItemId != 0 && indexOf(afterItemId) < 0)) {
        return false;
    }
    if (itemId == afterItemId) {
        return true;
    }
    QueueItem item = queue.takeAt(from);
    qsizetype position = 0;
    if (afterItemId != 0) {
        position = indexOf(afterItemId) + 1;
    }
    queue.insert(position, std::move(item));
    return true;
}

QString sanitizeMemberName(const QString &name, const QString &fallback)
{
    const QString clean = Discovery::sanitizeGroupName(name);
    const auto codes = clean.toUcs4();
    QString result;
    int count = 0;
    for (const char32_t code : codes) {
        if (count++ == SessionLimits::maxNameChars) {
            break;
        }
        result += QString::fromUcs4(&code, 1);
    }
    result = result.trimmed();
    return result.isEmpty() ? fallback : result;
}
} // namespace Araeplay
