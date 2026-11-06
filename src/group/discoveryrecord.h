// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QMap>
#include <QString>

#include <optional>

namespace Araeplay::Discovery
{
/// The mDNS service type of a group.
inline constexpr char serviceType[] = "_araeplay._tcp";
/// The version of the TXT record format. It is the value of the key `v`.
inline constexpr int recordVersion = 1;
/// A TXT entry is `key=value` and has at most 255 bytes (RFC 6763, section 6.1).
inline constexpr int maxEntryBytes = 255;
/// The longest group name in bytes of UTF-8. The entry is `name=` and the name.
inline constexpr int maxNameBytes = maxEntryBytes - 5;

using TxtMap = QMap<QString, QByteArray>;

/// The data that a group publishes. It has no secret. The join key is never part of it.
struct GroupRecord {
    int version = recordVersion;
    QString name;
    QByteArray serverHash;
    /// The random ID of the group. A browser uses it to find its own advertisement.
    QByteArray groupId;
    int memberCount = 0;
    /// True when the join window is closed.
    bool locked = false;
};

/// Remove control characters and format characters, trim white space, and cut the name to `maxNameBytes`
/// bytes of UTF-8. The function never cuts a character in two.
QString sanitizeGroupName(const QString &name);

/// Make the TXT entries of a record. The function sanitizes the name.
/// Return nothing when an entry is longer than `maxEntryBytes`.
std::optional<TxtMap> toTxt(const GroupRecord &record);

/// Read a record from TXT entries. When the version is the own version, all keys must be present and valid.
/// A record of another version needs only the key `v`. The function reads the other keys when it can.
/// Return nothing when the entries are not valid.
std::optional<GroupRecord> fromTxt(const TxtMap &txt);
} // namespace Araeplay::Discovery
