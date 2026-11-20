// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/discoveryrecord.h"

#include "group/rustwire.h"

namespace Araeplay::Discovery
{
namespace
{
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
    // The sanitizer is in the Rust crate araeplay_group_wire. Its character tables are made from Qt 6.11.2.
    // After an update of the Unicode data of Qt, make the tables again with `gen_golden --tables`.
    return RustWire::toQString(araeplay::group::wire_sanitize_group_name(RustWire::toWire(name)));
}

std::optional<TxtMap> toTxt(const GroupRecord &record)
{
    TxtMap txt;
    txt.insert(QStringLiteral("v"), QByteArray::number(record.version));
    txt.insert(QStringLiteral("name"), sanitizeGroupName(record.name).toUtf8());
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
    const auto id = QByteArray::fromHex(txt.value(QStringLiteral("id")));
    record.name = sanitizeGroupName(QString::fromUtf8(txt.value(QStringLiteral("name"))));
    record.groupId = id;
    record.memberCount = count.value_or(0);
    record.locked = locked.value_or(0) != 0;

    if (record.version != recordVersion) {
        return record;
    }
    const bool complete = txt.contains(QStringLiteral("name")) && count && locked && (*locked == 0 || *locked == 1)
        && !id.isEmpty();
    return complete ? std::optional<GroupRecord>(record) : std::nullopt;
}
} // namespace Araeplay::Discovery
