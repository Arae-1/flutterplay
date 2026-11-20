// SPDX-License-Identifier: GPL-3.0-or-later
// The bytes of the control messages are made and read by the Rust crate araeplay_group_wire. This file converts the types and calls the crate.
#include "group/grouplog.h"
#include "group/rustwire.h"
#include "group/sessionmessages.h"

namespace Araeplay::SessionWire
{
namespace
{
namespace Bridge = araeplay::group;
using namespace RustWire;

// Call a decoder of the crate. When the payload is wrong, write the reason to the log.
template<typename Message, typename Wire, typename Decoder, typename Convert>
std::optional<Message> decode(const char *name, QByteArrayView payload, Decoder decoder, Convert convert)
{
    Wire wire;
    const rust::String problem = decoder(RustBytes::view(payload), wire);
    if (!problem.empty()) {
        qCWarning(groupLog).noquote() << "A message of the kind" << name << "cannot be read:" << toQString(problem);
        return std::nullopt;
    }
    return convert(wire);
}
} // namespace

QByteArray encode(const Hello &message)
{
    return RustBytes::toArray(Bridge::wire_encode_session_hello({toWire(message.name)}));
}

QByteArray encode(const CommandMessage &message)
{
    return RustBytes::toArray(Bridge::wire_encode_command({message.requestId, toWire(message.command)}));
}

QByteArray encode(const Snapshot &message)
{
    return RustBytes::toArray(Bridge::wire_encode_snapshot({toWire(message.state), message.selfId, toWire(message.selfName)}));
}

QByteArray encode(const QueueInsert &message)
{
    return RustBytes::toArray(Bridge::wire_encode_queue_insert({message.version, message.afterItemId, toWire(message.item)}));
}

QByteArray encode(const QueueRemove &message)
{
    return RustBytes::toArray(Bridge::wire_encode_queue_remove({message.version, message.itemId}));
}

QByteArray encode(const QueueMove &message)
{
    return RustBytes::toArray(Bridge::wire_encode_queue_move({message.version, message.itemId, message.afterItemId}));
}

QByteArray encode(const QueueClear &message)
{
    return RustBytes::toArray(Bridge::wire_encode_queue_clear({message.version}));
}

QByteArray encode(const Playback &message)
{
    return RustBytes::toArray(Bridge::wire_encode_playback({message.version, message.currentItemId, message.playing, message.positionNs,
                                                            message.shuffle, quint8(message.repeat), message.upcomingItemId, message.advanced}));
}

QByteArray encode(const ModeChanged &message)
{
    return RustBytes::toArray(Bridge::wire_encode_mode_changed({message.version, quint8(message.mode)}));
}

QByteArray encode(const Members &message)
{
    return RustBytes::toArray(Bridge::wire_encode_members({message.version, toWireList<Bridge::WireMember>(message.members)}));
}

QByteArray encode(const SuggestionAdded &message)
{
    return RustBytes::toArray(Bridge::wire_encode_suggestion_added({message.version, toWire(message.suggestion)}));
}

QByteArray encode(const SuggestionRemoved &message)
{
    return RustBytes::toArray(Bridge::wire_encode_suggestion_removed({message.version, message.suggestionId, quint8(message.end)}));
}

QByteArray encode(const Notice &message)
{
    return RustBytes::toArray(Bridge::wire_encode_notice({toWire(message.memberName), quint8(message.action)}));
}

QByteArray encode(const Probe &message)
{
    return RustBytes::toArray(Bridge::wire_encode_probe({toWireList<Bridge::WireProbeSample>(message.samples)}));
}

QByteArray encode(const Result &message)
{
    return RustBytes::toArray(Bridge::wire_encode_result({message.requestId, quint8(message.result), toWire(message.winnerName)}));
}

std::optional<Hello> decodeHello(QByteArrayView payload)
{
    return decode<Hello, Bridge::WireSessionHello>("Hello", payload, Bridge::wire_decode_session_hello,
                                                   [](const auto &wire) { return Hello{toQString(wire.name)}; });
}

std::optional<CommandMessage> decodeCommand(QByteArrayView payload)
{
    return decode<CommandMessage, Bridge::WireCommandMessage>("Command", payload, Bridge::wire_decode_command, [](const auto &wire) {
        return CommandMessage{wire.request_id, fromWire(wire.command)};
    });
}

std::optional<Snapshot> decodeSnapshot(QByteArrayView payload)
{
    return decode<Snapshot, Bridge::WireSnapshot>("Snapshot", payload, Bridge::wire_decode_snapshot, [](const auto &wire) {
        return Snapshot{fromWire(wire.state), wire.self_id, toQString(wire.self_name)};
    });
}

std::optional<QueueInsert> decodeQueueInsert(QByteArrayView payload)
{
    return decode<QueueInsert, Bridge::WireQueueInsert>("QueueInsert", payload, Bridge::wire_decode_queue_insert, [](const auto &wire) {
        return QueueInsert{wire.version, wire.after_item_id, fromWire(wire.item)};
    });
}

std::optional<QueueRemove> decodeQueueRemove(QByteArrayView payload)
{
    return decode<QueueRemove, Bridge::WireQueueRemove>("QueueRemove", payload, Bridge::wire_decode_queue_remove,
                                                        [](const auto &wire) { return QueueRemove{wire.version, wire.item_id}; });
}

std::optional<QueueMove> decodeQueueMove(QByteArrayView payload)
{
    return decode<QueueMove, Bridge::WireQueueMove>("QueueMove", payload, Bridge::wire_decode_queue_move, [](const auto &wire) {
        return QueueMove{wire.version, wire.item_id, wire.after_item_id};
    });
}

std::optional<QueueClear> decodeQueueClear(QByteArrayView payload)
{
    return decode<QueueClear, Bridge::WireQueueClear>("QueueClear", payload, Bridge::wire_decode_queue_clear,
                                                      [](const auto &wire) { return QueueClear{wire.version}; });
}

std::optional<Playback> decodePlayback(QByteArrayView payload)
{
    return decode<Playback, Bridge::WirePlayback>("Playback", payload, Bridge::wire_decode_playback, [](const auto &wire) {
        return Playback{wire.version,         wire.current_item_id, wire.playing,          wire.position_ns,
                        wire.shuffle,         RepeatMode(wire.repeat), wire.upcoming_item_id, wire.advanced};
    });
}

std::optional<ModeChanged> decodeModeChanged(QByteArrayView payload)
{
    return decode<ModeChanged, Bridge::WireModeChanged>("ModeChanged", payload, Bridge::wire_decode_mode_changed, [](const auto &wire) {
        return ModeChanged{wire.version, GroupMode(wire.mode)};
    });
}

std::optional<Members> decodeMembers(QByteArrayView payload)
{
    return decode<Members, Bridge::WireMembers>("Members", payload, Bridge::wire_decode_members, [](const auto &wire) {
        return Members{wire.version, fromWireList<MemberInfo>(wire.members)};
    });
}

std::optional<SuggestionAdded> decodeSuggestionAdded(QByteArrayView payload)
{
    return decode<SuggestionAdded, Bridge::WireSuggestionAdded>("SuggestionAdded", payload, Bridge::wire_decode_suggestion_added,
                                                                [](const auto &wire) { return SuggestionAdded{wire.version, fromWire(wire.suggestion)}; });
}

std::optional<SuggestionRemoved> decodeSuggestionRemoved(QByteArrayView payload)
{
    return decode<SuggestionRemoved, Bridge::WireSuggestionRemoved>(
        "SuggestionRemoved", payload, Bridge::wire_decode_suggestion_removed,
        [](const auto &wire) { return SuggestionRemoved{wire.version, wire.suggestion_id, SuggestionEnd(wire.end)}; });
}

std::optional<Notice> decodeNotice(QByteArrayView payload)
{
    return decode<Notice, Bridge::WireNotice>("Notice", payload, Bridge::wire_decode_notice, [](const auto &wire) {
        return Notice{toQString(wire.member_name), NoticeAction(wire.action)};
    });
}

std::optional<Probe> decodeProbe(QByteArrayView payload)
{
    return decode<Probe, Bridge::WireProbe>("Probe", payload, Bridge::wire_decode_probe,
                                            [](const auto &wire) { return Probe{fromWireList<ProbeSample>(wire.samples)}; });
}

std::optional<Result> decodeResult(QByteArrayView payload)
{
    return decode<Result, Bridge::WireResult>("Result", payload, Bridge::wire_decode_result, [](const auto &wire) {
        return Result{wire.request_id, CommandResult(wire.result), toQString(wire.winner_name)};
    });
}
} // namespace Araeplay::SessionWire
