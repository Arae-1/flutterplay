// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/shortcutfile.h"

#include "ui/shim/shortcutstore.h"

#include <KConfigGroup>

namespace Flutterplay
{
namespace
{
const QString kShortcutsGroup = QStringLiteral("Shortcuts");
} // namespace

ShortcutFile::ShortcutFile(KSharedConfig::Ptr config)
    : m_config(std::move(config))
{
}

bool ShortcutFile::hasEntry(const QString &id) const
{
    return KConfigGroup(m_config, kShortcutsGroup).hasKey(id);
}

QString ShortcutFile::entry(const QString &id) const
{
    return KConfigGroup(m_config, kShortcutsGroup).readEntry(id, QString());
}

void ShortcutFile::writeEntry(const QString &id, const QString &sequence) const
{
    KConfigGroup(m_config, kShortcutsGroup).writeEntry(id, sequence);
}

void ShortcutFile::deleteEntry(const QString &id) const
{
    KConfigGroup(m_config, kShortcutsGroup).deleteEntry(id);
}

void ShortcutFile::sync() const
{
    m_config->sync();
}

namespace Shim
{
bool shortcutHasEntry(const ShortcutFile &file, const QString &id)
{
    return file.hasEntry(id);
}

QString shortcutValue(const ShortcutFile &file, const QString &id)
{
    return file.entry(id);
}

void shortcutWriteEntry(const ShortcutFile &file, const QString &id, const QString &sequence)
{
    file.writeEntry(id, sequence);
}

void shortcutDeleteEntry(const ShortcutFile &file, const QString &id)
{
    file.deleteEntry(id);
}

void shortcutSync(const ShortcutFile &file)
{
    file.sync();
}
} // namespace Shim
} // namespace Flutterplay
