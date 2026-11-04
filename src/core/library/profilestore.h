// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/serverprofile.h"

#include <QList>
#include <QString>

namespace Araeplay
{
/// The server profiles in the application database (app.sqlite). The passwords are not here.
/// The credential store keeps them under the id of the profile.
///
/// The class is not thread safe. Use it on one thread.
class ProfileStore
{
public:
    ProfileStore();
    ~ProfileStore();
    ProfileStore(const ProfileStore &) = delete;
    ProfileStore &operator=(const ProfileStore &) = delete;

    /// Open or create the database file. The path ":memory:" opens a database in memory.
    bool open(const QString &path);
    void close();

    QString lastError() const
    {
        return m_lastError;
    }

    QList<ServerProfile> profiles() const;

    /// Insert the profile, or update it when its id is stored. A profile without an id gets a new one.
    bool save(ServerProfile &profile);

    bool remove(const QString &id);

private:
    QString m_connectionName;
    QString m_lastError;
    bool m_open = false;
};
} // namespace Araeplay
