// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Conversions between Qt types and the types of the wire bridge of araeplay_group_ffi. Only the .cpp files of the group module include this header.
// A QString crosses as UTF-16 units and a QByteArray as bytes. Both keep their null state, because a null value and an empty value have different bytes.
#include "araeplay_group_ffi/src/wire.cxx.h"
#include "group/rustbytes.h"
#include "group/sessionmessages.h"

#include <QByteArray>
#include <QString>

namespace Araeplay::RustWire
{
using namespace araeplay::group;

inline WireText toWire(const QString &text)
{
    WireText wire;
    wire.null = text.isNull();
    wire.units.reserve(static_cast<std::size_t>(text.size()));
    for (const QChar unit : text) {
        wire.units.push_back(unit.unicode());
    }
    return wire;
}

inline QString toQString(const WireText &wire)
{
    if (wire.null) {
        return QString();
    }
    if (wire.units.empty()) {
        return QStringLiteral("");
    }
    return QString(reinterpret_cast<const QChar *>(wire.units.data()), static_cast<qsizetype>(wire.units.size()));
}

inline WireBlob toWire(const QByteArray &bytes)
{
    WireBlob wire;
    wire.null = bytes.isNull();
    wire.bytes.reserve(static_cast<std::size_t>(bytes.size()));
    for (const char byte : bytes) {
        wire.bytes.push_back(static_cast<std::uint8_t>(byte));
    }
    return wire;
}

inline QByteArray toByteArray(const WireBlob &wire)
{
    if (wire.null) {
        return QByteArray();
    }
    if (wire.bytes.empty()) {
        return QByteArray("", 0);
    }
    return RustBytes::toArray(wire.bytes);
}

inline QString toQString(const rust::String &text)
{
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

inline WireSong toWire(const SongInfo &song)
{
    return WireSong{toWire(song.songId), toWire(song.title), toWire(song.artist), toWire(song.album), song.durationMs};
}

inline SongInfo fromWire(const WireSong &wire)
{
    return SongInfo{toQString(wire.song_id), toQString(wire.title), toQString(wire.artist), toQString(wire.album), wire.duration_ms};
}

inline WireProbeSample toWire(const ProbeSample &sample)
{
    return WireProbeSample{toWire(sample.songId), toWire(sample.title), toWire(sample.artist)};
}

inline ProbeSample fromWire(const WireProbeSample &wire)
{
    return ProbeSample{toQString(wire.song_id), toQString(wire.title), toQString(wire.artist)};
}

inline WireItem toWire(const QueueItem &item)
{
    return WireItem{item.itemId, toWire(item.song), toWire(item.addedBy)};
}

inline QueueItem fromWire(const WireItem &wire)
{
    return QueueItem{wire.item_id, fromWire(wire.song), toQString(wire.added_by)};
}

inline WireSuggestion toWire(const Suggestion &suggestion)
{
    return WireSuggestion{suggestion.suggestionId, suggestion.memberId, toWire(suggestion.memberName), toWire(suggestion.song)};
}

inline Suggestion fromWire(const WireSuggestion &wire)
{
    return Suggestion{wire.suggestion_id, wire.member_id, toQString(wire.member_name), fromWire(wire.song)};
}

inline WireMember toWire(const MemberInfo &member)
{
    return WireMember{member.memberId, toWire(member.name)};
}

inline MemberInfo fromWire(const WireMember &wire)
{
    return MemberInfo{wire.member_id, toQString(wire.name)};
}

template<typename Wire, typename Item>
rust::Vec<Wire> toWireList(const QList<Item> &list)
{
    rust::Vec<Wire> wire;
    wire.reserve(static_cast<std::size_t>(list.size()));
    for (const Item &item : list) {
        wire.push_back(toWire(item));
    }
    return wire;
}

template<typename Item, typename Wire>
QList<Item> fromWireList(const rust::Vec<Wire> &wire)
{
    QList<Item> list;
    list.reserve(static_cast<qsizetype>(wire.size()));
    for (const Wire &item : wire) {
        list.append(fromWire(item));
    }
    return list;
}

inline WireState toWire(const GroupState &state)
{
    return WireState{toWire(state.groupName),
                     quint8(state.mode),
                     state.version,
                     toWireList<WireItem>(state.queue),
                     state.currentItemId,
                     state.playing,
                     state.positionNs,
                     state.shuffle,
                     quint8(state.repeat),
                     state.upcomingItemId,
                     state.advanced,
                     toWireList<WireMember>(state.members),
                     toWireList<WireSuggestion>(state.suggestions)};
}

inline GroupState fromWire(const WireState &wire)
{
    GroupState state;
    state.groupName = toQString(wire.group_name);
    state.mode = GroupMode(wire.mode);
    state.version = wire.version;
    state.queue = fromWireList<QueueItem>(wire.queue);
    state.currentItemId = wire.current_item_id;
    state.playing = wire.playing;
    state.positionNs = wire.position_ns;
    state.shuffle = wire.shuffle;
    state.repeat = RepeatMode(wire.repeat);
    state.upcomingItemId = wire.upcoming_item_id;
    state.advanced = wire.advanced;
    state.members = fromWireList<MemberInfo>(wire.members);
    state.suggestions = fromWireList<Suggestion>(wire.suggestions);
    return state;
}

inline WireCommand toWire(const Command &c)
{
    return WireCommand{quint8(c.kind),   c.id,          c.targetId,      quint8(c.placement), c.positionNs,  c.flag,
                       quint8(c.repeat), quint8(c.mode), toWire(c.song), c.stateSeen,        c.seenItemId, c.seenPlaying};
}

inline Command fromWire(const WireCommand &wire)
{
    Command c;
    c.kind = CommandKind(wire.kind);
    c.id = wire.id;
    c.targetId = wire.target_id;
    c.placement = Placement(wire.placement);
    c.positionNs = wire.position_ns;
    c.flag = wire.flag;
    c.repeat = RepeatMode(wire.repeat);
    c.mode = GroupMode(wire.mode);
    c.song = fromWire(wire.song);
    c.stateSeen = wire.state_seen;
    c.seenItemId = wire.seen_item_id;
    c.seenPlaying = wire.seen_playing;
    return c;
}
} // namespace Araeplay::RustWire
