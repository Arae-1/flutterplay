// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The class that holds the configuration file of Discord. The Rust bridge does not include this header (see discordfile.h).

#include <KSharedConfig>

#include <QString>

namespace Flutterplay
{
class DiscordFile
{
public:
    explicit DiscordFile(KSharedConfig::Ptr config);

    bool readBool(const QString &key, bool fallback) const;
    int readInt(const QString &key, int fallback) const;
    QString readText(const QString &key, const QString &fallback) const;
    void writeBool(const QString &key, bool value) const;
    void writeInt(const QString &key, int value) const;
    void writeText(const QString &key, const QString &value) const;
    void sync() const;

private:
    KSharedConfig::Ptr m_config;
};
} // namespace Flutterplay
