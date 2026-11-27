// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The group "Discord" of the settings file for the Rust object DiscordController.
// The bridge of the crate flutterplay_desktop includes this header, so this header has no KConfig include.
// The class DiscordFile is in discordstore.h.

#include <QString>

namespace Flutterplay
{
class DiscordFile;

namespace Shim
{
bool discordReadBool(const DiscordFile &file, const QString &key, bool fallback);
int discordReadInt(const DiscordFile &file, const QString &key, int fallback);
QString discordReadText(const DiscordFile &file, const QString &key, const QString &fallback);
void discordWriteBool(const DiscordFile &file, const QString &key, bool value);
void discordWriteInt(const DiscordFile &file, const QString &key, int value);
void discordWriteText(const DiscordFile &file, const QString &key, const QString &value);
void discordSync(const DiscordFile &file);
} // namespace Shim
} // namespace Flutterplay
