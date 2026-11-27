// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/discordfile.h"

#include "ui/shim/discordstore.h"

#include <KConfigGroup>

namespace Flutterplay
{
namespace
{
const QString kDiscordGroup = QStringLiteral("Discord");
} // namespace

DiscordFile::DiscordFile(KSharedConfig::Ptr config)
    : m_config(std::move(config))
{
}

bool DiscordFile::readBool(const QString &key, bool fallback) const
{
    return KConfigGroup(m_config, kDiscordGroup).readEntry(key, fallback);
}

int DiscordFile::readInt(const QString &key, int fallback) const
{
    return KConfigGroup(m_config, kDiscordGroup).readEntry(key, fallback);
}

QString DiscordFile::readText(const QString &key, const QString &fallback) const
{
    return KConfigGroup(m_config, kDiscordGroup).readEntry(key, fallback);
}

void DiscordFile::writeBool(const QString &key, bool value) const
{
    KConfigGroup(m_config, kDiscordGroup).writeEntry(key, value);
}

void DiscordFile::writeInt(const QString &key, int value) const
{
    KConfigGroup(m_config, kDiscordGroup).writeEntry(key, value);
}

void DiscordFile::writeText(const QString &key, const QString &value) const
{
    KConfigGroup(m_config, kDiscordGroup).writeEntry(key, value);
}

void DiscordFile::sync() const
{
    m_config->sync();
}

namespace Shim
{
bool discordReadBool(const DiscordFile &file, const QString &key, bool fallback)
{
    return file.readBool(key, fallback);
}

int discordReadInt(const DiscordFile &file, const QString &key, int fallback)
{
    return file.readInt(key, fallback);
}

QString discordReadText(const DiscordFile &file, const QString &key, const QString &fallback)
{
    return file.readText(key, fallback);
}

void discordWriteBool(const DiscordFile &file, const QString &key, bool value)
{
    file.writeBool(key, value);
}

void discordWriteInt(const DiscordFile &file, const QString &key, int value)
{
    file.writeInt(key, value);
}

void discordWriteText(const DiscordFile &file, const QString &key, const QString &value)
{
    file.writeText(key, value);
}

void discordSync(const DiscordFile &file)
{
    file.sync();
}
} // namespace Shim
} // namespace Flutterplay
