// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Make the Rust object DiscordController with its settings file.
// cxx-qt makes the object without a file, so this function attaches the file.
// Only the C++ application and the tests include this header.

#include "flutterplay_desktop/src/discord.cxxqt.h"
#include "ui/shim/discordstore.h"

#include <KSharedConfig>

#include <QObject>

#include <utility>

namespace Flutterplay::Shim
{
/// Make the Discord controller of the settings file of `config`. The object is the child of `parent` and owns its file.
inline Rust::DiscordController *makeDiscordController(KSharedConfig::Ptr config, QObject *parent)
{
    auto *discord = new Rust::DiscordController;
    discord->setParent(parent);
    // The file lives while the object lives.
    auto *file = new DiscordFile(std::move(config));
    QObject::connect(discord, &QObject::destroyed, [file]() {
        delete file;
    });
    discord->attach(file);
    return discord;
}
} // namespace Flutterplay::Shim
