// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/discoveryrecord.h"
#include "group/grouplog.h"
#include "group/sessionmessages.h"

#include <QDataStream>
#include <QIODevice>

namespace Araeplay::SessionWire
{
namespace
{
constexpr int streamVersion = QDataStream::Qt_6_0;
// A name in UTF-16 units. `sanitizeMemberName` limits code points, and one code point can use two units.
constexpr int maxNameUnits = 2 * SessionLimits::maxNameChars;

class Writer
{
public:
    Writer()
        : m_stream(&m_data, QIODevice::WriteOnly)
    {
        m_stream.setVersion(streamVersion);
    }
    Writer &u8(quint8 value)
    {
        m_stream << value;
        return *this;
    }
    Writer &u32(quint32 value)
    {
        m_stream << value;
        return *this;
    }
    Writer &u64(quint64 value)
    {
        m_stream << value;
        return *this;
    }
    Writer &i64(qint64 value)
    {
        m_stream << value;
        return *this;
    }
    Writer &boolean(bool value)
    {
        m_stream << value;
        return *this;
    }
    Writer &text(const QString &value)
    {
        m_stream << value;
        return *this;
    }
    Writer &song(const SongInfo &value)
    {
        return text(value.songId).text(value.title).text(value.artist).text(value.album).i64(value.durationMs);
    }
    Writer &item(const QueueItem &value)
    {
        return u64(value.itemId).song(value.song).text(value.addedBy);
    }
    Writer &suggestion(const Suggestion &value)
    {
        return u64(value.suggestionId).u32(value.memberId).text(value.memberName).song(value.song);
    }
    Writer &member(const MemberInfo &value)
    {
        return u32(value.memberId).text(value.name);
    }
    QByteArray take()
    {
        return m_data;
    }

private:
    QByteArray m_data;
    QDataStream m_stream;
};

// The reader sets a failure flag at the first wrong field. The caller checks `finished()` at the end.
class Reader
{
public:
    explicit Reader(QByteArrayView payload)
        : m_data(payload.toByteArray())
        , m_stream(m_data)
    {
        m_stream.setVersion(streamVersion);
    }
    quint8 u8()
    {
        quint8 value = 0;
        m_stream >> value;
        return value;
    }
    quint32 u32()
    {
        quint32 value = 0;
        m_stream >> value;
        return value;
    }
    quint64 u64()
    {
        quint64 value = 0;
        m_stream >> value;
        return value;
    }
    qint64 i64()
    {
        qint64 value = 0;
        m_stream >> value;
        return value;
    }
    bool boolean()
    {
        // A QDataStream bool is one byte. Only 0 and 1 are valid.
        const quint8 value = u8();
        if (value > 1) {
            fail("a flag is neither 0 nor 1");
        }
        return value == 1;
    }
    QString text(int maxUnits)
    {
        QString value;
        m_stream >> value;
        if (value.size() > maxUnits) {
            fail("a text is longer than the limit");
            return {};
        }
        return value;
    }
    /// The name of the group. It must be what `sanitizeGroupName` gives: no control or format characters, no edge spaces, at most 250 bytes of UTF-8.
    QString groupName()
    {
        const QString value = text(SessionLimits::maxGroupNameUnits);
        if (Discovery::sanitizeGroupName(value) != value) {
            fail("the name of the group has characters that are not allowed");
            return {};
        }
        return value;
    }
    SongInfo song()
    {
        SongInfo value;
        value.songId = text(SessionLimits::maxSongIdChars);
        value.title = text(SessionLimits::maxTextChars);
        value.artist = text(SessionLimits::maxTextChars);
        value.album = text(SessionLimits::maxTextChars);
        value.durationMs = i64();
        if (value.durationMs < 0 || value.durationMs > SessionLimits::maxSongDurationMs) {
            fail("the length of a song is outside the limits");
            value.durationMs = 0;
        }
        return value;
    }
    ProbeSample probeSample()
    {
        ProbeSample value;
        value.songId = text(SessionLimits::maxSongIdChars);
        value.title = text(SessionLimits::maxTextChars);
        value.artist = text(SessionLimits::maxTextChars);
        return value;
    }
    QueueItem item()
    {
        QueueItem value;
        value.itemId = u64();
        value.song = song();
        value.addedBy = text(maxNameUnits);
        return value;
    }
    Suggestion suggestion()
    {
        Suggestion value;
        value.suggestionId = u64();
        value.memberId = u32();
        value.memberName = text(maxNameUnits);
        value.song = song();
        return value;
    }
    MemberInfo member()
    {
        MemberInfo value;
        value.memberId = u32();
        value.name = text(maxNameUnits);
        return value;
    }
    /// Read the length of a list. A length above the limit makes the reader fail and returns 0.
    int count(int limit)
    {
        const quint32 value = u32();
        if (value > quint32(limit)) {
            fail("a list is longer than the limit");
            return 0;
        }
        return int(value);
    }
    template<typename Enum>
    Enum enumeration(quint8 first, quint8 last)
    {
        const quint8 value = u8();
        if (value < first || value > last) {
            fail("a value is outside the range of its kind");
            return Enum(first);
        }
        return Enum(value);
    }
    /// True when no field was wrong, the data was complete, and no byte is left.
    bool finished()
    {
        return failure().isEmpty();
    }
    /// The first problem as a text for the log, with the byte position. Empty when the data is correct.
    QString failure()
    {
        if (m_failed) {
            return QStringLiteral("%1 (at byte %2 of %3)").arg(QLatin1String(m_reason)).arg(m_position).arg(m_data.size());
        }
        if (m_stream.status() != QDataStream::Ok) {
            return QStringLiteral("the data ends too early (%1 bytes)").arg(m_data.size());
        }
        if (!m_stream.atEnd()) {
            return QStringLiteral("%1 bytes are left after the last field").arg(m_data.size() - m_stream.device()->pos());
        }
        return {};
    }

private:
    void fail(const char *reason)
    {
        if (!m_failed) {
            m_failed = true;
            m_reason = reason;
            m_position = m_stream.device()->pos();
        }
    }

    QByteArray m_data;
    QDataStream m_stream;
    bool m_failed = false;
    const char *m_reason = "";
    qint64 m_position = 0;
};

template<typename Message>
std::optional<Message> result(Reader &reader, const char *name, Message &&message)
{
    if (const QString problem = reader.failure(); !problem.isEmpty()) {
        qCWarning(groupLog).noquote() << "A message of the kind" << name << "cannot be read:" << problem;
        return std::nullopt;
    }
    return std::forward<Message>(message);
}

void writeState(Writer &writer, const GroupState &state)
{
    writer.text(state.groupName);
    writer.u8(quint8(state.mode)).u64(state.version).u64(state.currentItemId).boolean(state.playing).i64(state.positionNs);
    writer.boolean(state.shuffle).u8(quint8(state.repeat)).u64(state.upcomingItemId).boolean(state.advanced);
    writer.u32(quint32(state.queue.size()));
    for (const QueueItem &item : state.queue) {
        writer.item(item);
    }
    writer.u32(quint32(state.members.size()));
    for (const MemberInfo &member : state.members) {
        writer.member(member);
    }
    writer.u32(quint32(state.suggestions.size()));
    for (const Suggestion &suggestion : state.suggestions) {
        writer.suggestion(suggestion);
    }
}

GroupState readState(Reader &reader)
{
    GroupState state;
    state.groupName = reader.groupName();
    state.mode = reader.enumeration<GroupMode>(1, 2);
    state.version = reader.u64();
    state.currentItemId = reader.u64();
    state.playing = reader.boolean();
    state.positionNs = reader.i64();
    state.shuffle = reader.boolean();
    state.repeat = reader.enumeration<RepeatMode>(0, 2);
    state.upcomingItemId = reader.u64();
    state.advanced = reader.boolean();
    for (int i = reader.count(SessionLimits::maxQueueItems); i > 0; --i) {
        state.queue.append(reader.item());
    }
    for (int i = reader.count(SessionLimits::maxMembers); i > 0; --i) {
        state.members.append(reader.member());
    }
    for (int i = reader.count(SessionLimits::maxSuggestions); i > 0; --i) {
        state.suggestions.append(reader.suggestion());
    }
    return state;
}
} // namespace

QByteArray encode(const Hello &message)
{
    return Writer().text(message.name).take();
}

QByteArray encode(const CommandMessage &message)
{
    const Command &c = message.command;
    return Writer()
        .u32(message.requestId)
        .u8(quint8(c.kind))
        .u64(c.id)
        .u64(c.targetId)
        .u8(quint8(c.placement))
        .i64(c.positionNs)
        .boolean(c.flag)
        .u8(quint8(c.repeat))
        .u8(quint8(c.mode))
        .song(c.song)
        .boolean(c.stateSeen)
        .u64(c.seenItemId)
        .boolean(c.seenPlaying)
        .take();
}

QByteArray encode(const Snapshot &message)
{
    Writer writer;
    writeState(writer, message.state);
    return writer.u32(message.selfId).text(message.selfName).take();
}

QByteArray encode(const QueueInsert &message)
{
    return Writer().u64(message.version).u64(message.afterItemId).item(message.item).take();
}

QByteArray encode(const QueueRemove &message)
{
    return Writer().u64(message.version).u64(message.itemId).take();
}

QByteArray encode(const QueueMove &message)
{
    return Writer().u64(message.version).u64(message.itemId).u64(message.afterItemId).take();
}

QByteArray encode(const QueueClear &message)
{
    return Writer().u64(message.version).take();
}

QByteArray encode(const Playback &message)
{
    return Writer()
        .u64(message.version)
        .u64(message.currentItemId)
        .boolean(message.playing)
        .i64(message.positionNs)
        .boolean(message.shuffle)
        .u8(quint8(message.repeat))
        .u64(message.upcomingItemId)
        .boolean(message.advanced)
        .take();
}

QByteArray encode(const ModeChanged &message)
{
    return Writer().u64(message.version).u8(quint8(message.mode)).take();
}

QByteArray encode(const Members &message)
{
    Writer writer;
    writer.u64(message.version).u32(quint32(message.members.size()));
    for (const MemberInfo &member : message.members) {
        writer.member(member);
    }
    return writer.take();
}

QByteArray encode(const SuggestionAdded &message)
{
    return Writer().u64(message.version).suggestion(message.suggestion).take();
}

QByteArray encode(const SuggestionRemoved &message)
{
    return Writer().u64(message.version).u64(message.suggestionId).u8(quint8(message.end)).take();
}

QByteArray encode(const Notice &message)
{
    return Writer().text(message.memberName).u8(quint8(message.action)).take();
}

QByteArray encode(const Probe &message)
{
    Writer writer;
    writer.u32(quint32(message.samples.size()));
    for (const ProbeSample &sample : message.samples) {
        writer.text(sample.songId).text(sample.title).text(sample.artist);
    }
    return writer.take();
}

QByteArray encode(const Result &message)
{
    return Writer().u32(message.requestId).u8(quint8(message.result)).text(message.winnerName).take();
}

std::optional<Hello> decodeHello(QByteArrayView payload)
{
    Reader reader(payload);
    Hello message;
    message.name = reader.text(maxNameUnits);
    return result(reader, "Hello", std::move(message));
}

std::optional<CommandMessage> decodeCommand(QByteArrayView payload)
{
    Reader reader(payload);
    CommandMessage message;
    Command &c = message.command;
    message.requestId = reader.u32();
    c.kind = reader.enumeration<CommandKind>(1, 18);
    c.id = reader.u64();
    c.targetId = reader.u64();
    c.placement = reader.enumeration<Placement>(0, 3);
    c.positionNs = reader.i64();
    c.flag = reader.boolean();
    c.repeat = reader.enumeration<RepeatMode>(0, 2);
    c.mode = reader.enumeration<GroupMode>(1, 2);
    c.song = reader.song();
    c.stateSeen = reader.boolean();
    c.seenItemId = reader.u64();
    c.seenPlaying = reader.boolean();
    return result(reader, "Command", std::move(message));
}

std::optional<Snapshot> decodeSnapshot(QByteArrayView payload)
{
    Reader reader(payload);
    Snapshot message;
    message.state = readState(reader);
    message.selfId = reader.u32();
    message.selfName = reader.text(maxNameUnits);
    return result(reader, "Snapshot", std::move(message));
}

std::optional<QueueInsert> decodeQueueInsert(QByteArrayView payload)
{
    Reader reader(payload);
    QueueInsert message;
    message.version = reader.u64();
    message.afterItemId = reader.u64();
    message.item = reader.item();
    return result(reader, "QueueInsert", std::move(message));
}

std::optional<QueueRemove> decodeQueueRemove(QByteArrayView payload)
{
    Reader reader(payload);
    QueueRemove message;
    message.version = reader.u64();
    message.itemId = reader.u64();
    return result(reader, "QueueRemove", std::move(message));
}

std::optional<QueueMove> decodeQueueMove(QByteArrayView payload)
{
    Reader reader(payload);
    QueueMove message;
    message.version = reader.u64();
    message.itemId = reader.u64();
    message.afterItemId = reader.u64();
    return result(reader, "QueueMove", std::move(message));
}

std::optional<QueueClear> decodeQueueClear(QByteArrayView payload)
{
    Reader reader(payload);
    QueueClear message;
    message.version = reader.u64();
    return result(reader, "QueueClear", std::move(message));
}

std::optional<Playback> decodePlayback(QByteArrayView payload)
{
    Reader reader(payload);
    Playback message;
    message.version = reader.u64();
    message.currentItemId = reader.u64();
    message.playing = reader.boolean();
    message.positionNs = reader.i64();
    message.shuffle = reader.boolean();
    message.repeat = reader.enumeration<RepeatMode>(0, 2);
    message.upcomingItemId = reader.u64();
    message.advanced = reader.boolean();
    return result(reader, "Playback", std::move(message));
}

std::optional<ModeChanged> decodeModeChanged(QByteArrayView payload)
{
    Reader reader(payload);
    ModeChanged message;
    message.version = reader.u64();
    message.mode = reader.enumeration<GroupMode>(1, 2);
    return result(reader, "ModeChanged", std::move(message));
}

std::optional<Members> decodeMembers(QByteArrayView payload)
{
    Reader reader(payload);
    Members message;
    message.version = reader.u64();
    for (int i = reader.count(SessionLimits::maxMembers); i > 0; --i) {
        message.members.append(reader.member());
    }
    return result(reader, "Members", std::move(message));
}

std::optional<SuggestionAdded> decodeSuggestionAdded(QByteArrayView payload)
{
    Reader reader(payload);
    SuggestionAdded message;
    message.version = reader.u64();
    message.suggestion = reader.suggestion();
    return result(reader, "SuggestionAdded", std::move(message));
}

std::optional<SuggestionRemoved> decodeSuggestionRemoved(QByteArrayView payload)
{
    Reader reader(payload);
    SuggestionRemoved message;
    message.version = reader.u64();
    message.suggestionId = reader.u64();
    message.end = reader.enumeration<SuggestionEnd>(1, 3);
    return result(reader, "SuggestionRemoved", std::move(message));
}

std::optional<Notice> decodeNotice(QByteArrayView payload)
{
    Reader reader(payload);
    Notice message;
    message.memberName = reader.text(maxNameUnits);
    message.action = reader.enumeration<NoticeAction>(1, 6);
    return result(reader, "Notice", std::move(message));
}

std::optional<Probe> decodeProbe(QByteArrayView payload)
{
    Reader reader(payload);
    Probe message;
    for (int i = reader.count(SessionLimits::maxProbeSamples); i > 0; --i) {
        message.samples.append(reader.probeSample());
    }
    return result(reader, "Probe", std::move(message));
}

std::optional<Result> decodeResult(QByteArrayView payload)
{
    Reader reader(payload);
    Result message;
    message.requestId = reader.u32();
    message.result = reader.enumeration<CommandResult>(0, 12);
    message.winnerName = reader.text(maxNameUnits);
    return result(reader, "Result", std::move(message));
}
} // namespace Araeplay::SessionWire
