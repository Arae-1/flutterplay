// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/discoveryrecord.h"

namespace Araeplay::Discovery
{
namespace
{
bool isRemoved(QChar::Category category)
{
    return category == QChar::Other_Control || category == QChar::Other_Format
        || category == QChar::Separator_Line || category == QChar::Separator_Paragraph
        || category == QChar::Other_Surrogate || category == QChar::Other_NotAssigned;
}

bool fitsEntry(const QString &key, const QByteArray &value)
{
    return key.toUtf8().size() + 1 + value.size() <= maxEntryBytes;
}

std::optional<int> readInt(const TxtMap &txt, const QString &key)
{
    const auto it = txt.constFind(key);
    if (it == txt.constEnd()) {
        return std::nullopt;
    }
    bool ok = false;
    const int value = it->toInt(&ok);
    if (!ok || value < 0) {
        return std::nullopt;
    }
    return value;
}
} // namespace

QString sanitizeGroupName(const QString &name)
{
    QString clean;
    clean.reserve(name.size());
    for (const char32_t code : name.toUcs4()) {
        if (!isRemoved(QChar::category(code))) {
            clean += QString::fromUcs4(&code, 1);
        }
    }
    clean = clean.trimmed();

    QString result;
    qsizetype bytes = 0;
    for (const char32_t code : clean.toUcs4()) {
        const QString character = QString::fromUcs4(&code, 1);
        const qsizetype size = character.toUtf8().size();
        if (bytes + size > maxNameBytes) {
            break;
        }
        bytes += size;
        result += character;
    }
    return result.trimmed();
}

std::optional<TxtMap> toTxt(const GroupRecord &record)
{
    TxtMap txt;
    txt.insert(QStringLiteral("v"), QByteArray::number(record.version));
    txt.insert(QStringLiteral("name"), sanitizeGroupName(record.name).toUtf8());
    txt.insert(QStringLiteral("sh"), record.serverHash.toHex());
    txt.insert(QStringLiteral("id"), record.groupId.toHex());
    txt.insert(QStringLiteral("n"), QByteArray::number(record.memberCount));
    txt.insert(QStringLiteral("locked"), record.locked ? "1" : "0");
    for (auto it = txt.constBegin(); it != txt.constEnd(); ++it) {
        if (!fitsEntry(it.key(), it.value())) {
            return std::nullopt;
        }
    }
    return txt;
}

std::optional<GroupRecord> fromTxt(const TxtMap &txt)
{
    const auto version = readInt(txt, QStringLiteral("v"));
    if (!version) {
        return std::nullopt;
    }
    GroupRecord record;
    record.version = *version;

    const auto count = readInt(txt, QStringLiteral("n"));
    const auto locked = readInt(txt, QStringLiteral("locked"));
    const auto hash = QByteArray::fromHex(txt.value(QStringLiteral("sh")));
    const auto id = QByteArray::fromHex(txt.value(QStringLiteral("id")));
    record.name = sanitizeGroupName(QString::fromUtf8(txt.value(QStringLiteral("name"))));
    record.serverHash = hash;
    record.groupId = id;
    record.memberCount = count.value_or(0);
    record.locked = locked.value_or(0) != 0;

    if (record.version != recordVersion) {
        return record;
    }
    const bool complete = txt.contains(QStringLiteral("name")) && count && locked && (*locked == 0 || *locked == 1)
        && !hash.isEmpty() && !id.isEmpty();
    return complete ? std::optional<GroupRecord>(record) : std::nullopt;
}
} // namespace Araeplay::Discovery
