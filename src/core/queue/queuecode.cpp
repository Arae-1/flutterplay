// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/queuecode.h"

#include <QFile>
#include <QRegularExpression>

#include <array>

namespace Araeplay
{
namespace
{
const QLatin1String kPrefix("araeplay-queue:");
const QLatin1String kPlaylistPrefix("araeplay-playlist:");
constexpr int kChecksumBytes = 4;
/// The most characters of a code that is read. The base64 text of the largest data, with some room.
constexpr qsizetype kMaxTextChars = QueueCode::kMaxDataBytes * 4 / 3 + 64;

std::array<quint32, 256> makeCrcTable()
{
    std::array<quint32, 256> table{};
    for (quint32 i = 0; i < 256; ++i) {
        quint32 value = i;
        for (int bit = 0; bit < 8; ++bit) {
            value = (value & 1) ? (0xEDB88320u ^ (value >> 1)) : (value >> 1);
        }
        table[i] = value;
    }
    return table;
}

bool isQuote(QChar c)
{
    static const QString quotes = QStringLiteral("\"'`<>«»‘’‚‛“”„‟‹›");
    return quotes.contains(c);
}

/// Remove white space and invisible format characters everywhere, and quotes at the two ends.
QString cleaned(const QString &text)
{
    QString result;
    result.reserve(qMin<qsizetype>(text.size(), kMaxTextChars + 1));
    for (const QChar c : text) {
        if (c.isSpace() || c.category() == QChar::Other_Format || c == QChar(0xFEFF)) {
            continue;
        }
        result.append(c);
    }
    qsizetype begin = 0;
    qsizetype end = result.size();
    while (begin < end && isQuote(result.at(begin))) {
        ++begin;
    }
    while (end > begin && isQuote(result.at(end - 1))) {
        --end;
    }
    return result.mid(begin, end - begin);
}

QueueCode::Decoded failure(QueueCode::Error error)
{
    QueueCode::Decoded decoded;
    decoded.error = error;
    return decoded;
}
} // namespace

quint32 QueueCode::crc32(const QByteArray &bytes)
{
    static const std::array<quint32, 256> table = makeCrcTable();
    quint32 crc = 0xFFFFFFFFu;
    for (const char byte : bytes) {
        crc = table[(crc ^ quint8(byte)) & 0xFF] ^ (crc >> 8);
    }
    return crc ^ 0xFFFFFFFFu;
}

bool QueueCode::isSafeId(const QString &id)
{
    if (id.isEmpty() || id.size() > kMaxIdLength) {
        return false;
    }
    for (const QChar c : id) {
        const char16_t u = c.unicode();
        const bool ok = (u >= 'A' && u <= 'Z') || (u >= 'a' && u <= 'z') || (u >= '0' && u <= '9') || u == '-' || u == '_';
        if (!ok) {
            return false;
        }
    }
    return true;
}

QString QueueCode::encode(const QStringList &ids, Error *error)
{
    const auto fail = [error](Error reason) {
        if (error) {
            *error = reason;
        }
        return QString();
    };
    if (ids.isEmpty()) {
        return fail(Error::NoSongs);
    }
    if (ids.size() > kMaxSongs) {
        return fail(Error::TooLarge);
    }
    for (const QString &id : ids) {
        if (!isSafeId(id)) {
            return fail(Error::InvalidId);
        }
    }
    const QByteArray payload = ids.join(QLatin1Char('\n')).toUtf8();
    QByteArray data;
    data.reserve(kChecksumBytes + payload.size());
    const quint32 checksum = crc32(payload);
    for (int shift = 24; shift >= 0; shift -= 8) {
        data.append(char((checksum >> shift) & 0xFF));
    }
    data.append(qCompress(payload, 9));
    if (error) {
        *error = Error::None;
    }
    return kPrefix + QString::number(kVersion) + QLatin1Char(':') + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals));
}

QString QueueCode::encodePlaylist(const QString &name, const QStringList &ids, Error *error)
{
    const auto fail = [error](Error reason) {
        if (error) {
            *error = reason;
        }
        return QString();
    };
    if (ids.isEmpty()) {
        return fail(Error::NoSongs);
    }
    if (ids.size() > kMaxSongs) {
        return fail(Error::TooLarge);
    }
    for (const QString &id : ids) {
        if (!isSafeId(id)) {
            return fail(Error::InvalidId);
        }
    }
    QString normalizedName = name;
    for (QChar &c : normalizedName) {
        if (c == QLatin1Char('\r') || c == QLatin1Char('\n') || c.unicode() < 0x20) {
            c = QLatin1Char(' ');
        }
    }
    normalizedName = normalizedName.trimmed();
    if (normalizedName.isEmpty()) {
        normalizedName = QStringLiteral("Playlist");
    }
    normalizedName.truncate(kMaxNameLength);
    const QByteArray payload = (normalizedName + QLatin1Char('\n') + ids.join(QLatin1Char('\n'))).toUtf8();
    QByteArray data;
    data.reserve(kChecksumBytes + payload.size());
    const quint32 checksum = crc32(payload);
    for (int shift = 24; shift >= 0; shift -= 8) {
        data.append(char((checksum >> shift) & 0xFF));
    }
    data.append(qCompress(payload, 9));
    if (error) {
        *error = Error::None;
    }
    return kPlaylistPrefix + QString::number(kVersion) + QLatin1Char(':')
        + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals));
}

QueueCode::Decoded QueueCode::decode(const QString &text)
{
    if (text.size() > kMaxTextChars * 2) {
        // Too long to be a code, even with white space in it. Do not even clean it.
        return failure(Error::TooLarge);
    }
    const QString code = cleaned(text);
    const bool isQueue = code.startsWith(kPrefix, Qt::CaseInsensitive);
    const bool isPlaylist = !isQueue && code.startsWith(kPlaylistPrefix, Qt::CaseInsensitive);
    if (!isQueue && !isPlaylist) {
        return failure(Error::NotACode);
    }
    const qsizetype prefixSize = isPlaylist ? kPlaylistPrefix.size() : kPrefix.size();
    const qsizetype versionEnd = code.indexOf(QLatin1Char(':'), prefixSize);
    if (versionEnd < 0) {
        return failure(Error::NotACode);
    }
    const QString versionText = code.mid(prefixSize, versionEnd - prefixSize);
    if (versionText.isEmpty() || versionText.size() > 9) {
        return failure(Error::NotACode);
    }
    for (const QChar c : versionText) {
        if (c < QLatin1Char('0') || c > QLatin1Char('9')) {
            return failure(Error::NotACode);
        }
    }
    const int version = versionText.toInt();
    if (version < 1) {
        return failure(Error::NotACode);
    }
    if (version > kVersion) {
        return failure(Error::NewerVersion);
    }
    if (code.size() > kMaxTextChars) {
        return failure(Error::TooLarge);
    }

    const QByteArray encoded = code.mid(versionEnd + 1).toLatin1();
    if (encoded.isEmpty()) {
        return failure(Error::Damaged);
    }
    const auto result = QByteArray::fromBase64Encoding(encoded, QByteArray::Base64UrlEncoding | QByteArray::AbortOnBase64DecodingErrors);
    if (!result || result.decoded.size() < kChecksumBytes + 4) {
        return failure(Error::Damaged);
    }
    const QByteArray &data = result.decoded;
    if (data.size() > kMaxDataBytes) {
        return failure(Error::TooLarge);
    }
    quint32 expected = 0;
    for (int i = 0; i < kChecksumBytes; ++i) {
        expected = (expected << 8) | quint8(data.at(i));
    }
    const QByteArray compressed = data.mid(kChecksumBytes);
    // qCompress() starts with the size of the payload (4 bytes, big endian). Check it before qUncompress() allocates memory for it.
    quint32 payloadSize = 0;
    for (int i = 0; i < 4; ++i) {
        payloadSize = (payloadSize << 8) | quint8(compressed.at(i));
    }
    // The encoder never makes a payload above the limit, so a larger size in the header means damage.
    if (payloadSize > quint32(kMaxDataBytes)) {
        return failure(Error::Damaged);
    }
    const QByteArray payload = qUncompress(compressed);
    if (payload.isEmpty() && payloadSize != 0) {
        return failure(Error::Damaged);
    }
    if (crc32(payload) != expected) {
        return failure(Error::Damaged);
    }
    if (payload.isEmpty()) {
        return failure(Error::NoSongs);
    }
    // Count the lines before the list is made, so a payload of many empty lines costs no memory.
    const qsizetype maxNewlines = isPlaylist ? kMaxSongs : (kMaxSongs - 1);
    if (payload.count('\n') > maxNewlines) {
        return failure(Error::TooLarge);
    }
    Decoded decoded;
    const QList<QByteArray> lines = payload.split('\n');
    qsizetype startLine = 0;
    if (isPlaylist) {
        decoded.name = QString::fromUtf8(lines.constFirst());
        if (decoded.name.isEmpty() || decoded.name.size() > kMaxNameLength) {
            return failure(Error::Damaged);
        }
        for (const QChar c : std::as_const(decoded.name)) {
            if (c.unicode() < 0x20) {
                return failure(Error::Damaged);
            }
        }
        if (lines.size() < 2) {
            return failure(Error::NoSongs);
        }
        startLine = 1;
    }
    decoded.ids.reserve(lines.size() - startLine);
    for (qsizetype i = startLine; i < lines.size(); ++i) {
        const QString id = QString::fromUtf8(lines.at(i));
        if (!isSafeId(id)) {
            return failure(Error::InvalidId);
        }
        decoded.ids.append(id);
    }
    return decoded;
}

QueueCode::Decoded QueueCode::decodeFile(const QString &path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return failure(Error::Unreadable);
    }
    if (file.size() > kMaxFileBytes) {
        return failure(Error::TooLarge);
    }
    // The size of a special file can be 0, so the read has its own limit.
    const QByteArray bytes = file.read(kMaxFileBytes + 1);
    if (bytes.size() > kMaxFileBytes) {
        return failure(Error::TooLarge);
    }
    return decode(QString::fromUtf8(bytes));
}

bool QueueCode::writeFile(const QString &path, const QString &code)
{
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return false;
    }
    const QByteArray bytes = code.toUtf8() + '\n';
    return file.write(bytes) == bytes.size() && file.flush();
}
} // namespace Araeplay
