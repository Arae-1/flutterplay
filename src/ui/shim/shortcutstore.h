// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The class that holds the configuration file of the shortcuts. It is not part of the Rust bridge (see shortcutfile.h).

#include <KSharedConfig>

#include <QString>

namespace Flutterplay
{
class ShortcutFile
{
public:
    explicit ShortcutFile(KSharedConfig::Ptr config);

    bool hasEntry(const QString &id) const;
    QString entry(const QString &id) const;
    void writeEntry(const QString &id, const QString &sequence) const;
    void deleteEntry(const QString &id) const;
    void sync() const;

private:
    KSharedConfig::Ptr m_config;
};
} // namespace Flutterplay
