// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/discordprotocol.h"

#include <QJsonDocument>

#include <QtEndian>

namespace Araeplay::DiscordIpc
{
QByteArray encodeFrame(Op op, const QByteArray &payload)
{
    QByteArray bytes(kHeaderSize, Qt::Uninitialized);
    qToLittleEndian<quint32>(static_cast<quint32>(op), bytes.data());
    qToLittleEndian<quint32>(static_cast<quint32>(payload.size()), bytes.data() + 4);
    bytes.append(payload);
    return bytes;
}

void FrameDecoder::feed(const QByteArray &bytes)
{
    if (!m_failed) {
        m_buffer.append(bytes);
    }
}

std::optional<Frame> FrameDecoder::next()
{
    if (m_failed || m_buffer.size() < kHeaderSize) {
        return std::nullopt;
    }
    const quint32 op = qFromLittleEndian<quint32>(m_buffer.constData());
    const quint32 length = qFromLittleEndian<quint32>(m_buffer.constData() + 4);
    if (op > static_cast<quint32>(Op::Pong) || length > kMaxPayloadSize) {
        m_failed = true;
        m_buffer.clear();
        return std::nullopt;
    }
    if (m_buffer.size() < kHeaderSize + static_cast<qsizetype>(length)) {
        return std::nullopt;
    }
    Frame frame;
    frame.op = static_cast<Op>(op);
    frame.payload = m_buffer.mid(kHeaderSize, length);
    m_buffer.remove(0, kHeaderSize + length);
    return frame;
}

QByteArray handshakePayload(const QString &applicationId)
{
    return QJsonDocument(QJsonObject{{QStringLiteral("v"), 1}, {QStringLiteral("client_id"), applicationId}}).toJson(QJsonDocument::Compact);
}

QByteArray setActivityPayload(qint64 pid, const std::optional<QJsonObject> &activity, const QString &nonce)
{
    const QJsonObject args{{QStringLiteral("pid"), pid}, {QStringLiteral("activity"), activity ? QJsonValue(*activity) : QJsonValue(QJsonValue::Null)}};
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("SET_ACTIVITY")}, {QStringLiteral("args"), args}, {QStringLiteral("nonce"), nonce}};
    return QJsonDocument(command).toJson(QJsonDocument::Compact);
}

std::optional<Message> parseMessage(const QByteArray &payload)
{
    const QJsonDocument document = QJsonDocument::fromJson(payload);
    if (!document.isObject()) {
        return std::nullopt;
    }
    const QJsonObject object = document.object();
    Message message;
    message.cmd = object.value(QLatin1String("cmd")).toString();
    message.evt = object.value(QLatin1String("evt")).toString();
    message.nonce = object.value(QLatin1String("nonce")).toString();
    // An error event holds its values in "data". The payload of a Close frame holds them at the top.
    const QJsonObject data = object.value(QLatin1String("data")).toObject();
    const QJsonObject &source = data.contains(QLatin1String("code")) ? data : object;
    message.errorCode = source.value(QLatin1String("code")).toInt();
    message.errorMessage = source.value(QLatin1String("message")).toString();
    return message;
}
} // namespace Araeplay::DiscordIpc
