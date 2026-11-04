// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/profilestore.h"

#include "core/library/sqlmigrations.h"

#include <QSqlDatabase>
#include <QSqlError>
#include <QSqlQuery>
#include <QUuid>

namespace Araeplay
{
namespace
{
const QString kMigrationDirectory = QStringLiteral(":/araeplay/library/profile_migrations");
} // namespace

ProfileStore::ProfileStore()
    : m_connectionName(QStringLiteral("araeplay-profiles-") + QUuid::createUuid().toString(QUuid::WithoutBraces))
{
}

ProfileStore::~ProfileStore()
{
    close();
}

bool ProfileStore::open(const QString &path)
{
    close();
    m_lastError.clear();

    QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), m_connectionName);
    db.setDatabaseName(path);
    if (!db.open()) {
        m_lastError = db.lastError().text();
        db = QSqlDatabase();
        QSqlDatabase::removeDatabase(m_connectionName);
        return false;
    }
    m_open = true;
    if (!applyMigrations(db, kMigrationDirectory, &m_lastError)) {
        close();
        return false;
    }
    return true;
}

void ProfileStore::close()
{
    if (!m_open) {
        return;
    }
    m_open = false;
    {
        QSqlDatabase db = QSqlDatabase::database(m_connectionName, false);
        db.close();
    }
    QSqlDatabase::removeDatabase(m_connectionName);
}

QList<ServerProfile> ProfileStore::profiles() const
{
    QList<ServerProfile> result;
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    if (query.exec(QStringLiteral("SELECT id, base_url, user_name, plain_http_confirmed_url FROM profile ORDER BY rowid"))) {
        while (query.next()) {
            result.append(ServerProfile{QUrl(query.value(1).toString()), query.value(2).toString(), query.value(0).toString(), QUrl(query.value(3).toString())});
        }
    }
    return result;
}

bool ProfileStore::save(ServerProfile &profile)
{
    if (profile.id.isEmpty()) {
        profile.id = QUuid::createUuid().toString(QUuid::WithoutBraces);
    }
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("INSERT INTO profile(id, base_url, user_name, plain_http_confirmed_url) VALUES(?, ?, ?, ?) "
                                 "ON CONFLICT(id) DO UPDATE SET base_url = excluded.base_url, user_name = excluded.user_name, "
                                 "plain_http_confirmed_url = excluded.plain_http_confirmed_url"));
    query.addBindValue(profile.id);
    query.addBindValue(profile.baseUrl.toString(QUrl::FullyEncoded));
    query.addBindValue(profile.userName);
    query.addBindValue(profile.plainHttpConfirmedUrl.toString(QUrl::FullyEncoded));
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return false;
    }
    return true;
}

bool ProfileStore::remove(const QString &id)
{
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("DELETE FROM profile WHERE id = ?"));
    query.addBindValue(id);
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return false;
    }
    return true;
}
} // namespace Araeplay
