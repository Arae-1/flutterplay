// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/profilestore.h"

#include "core/library/sqlmigrations.h"

#include <QSqlDatabase>
#include <QSqlError>
#include <QSqlQuery>
#include <QUuid>

namespace Araeplay
{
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

    bool ready = false;
    {
        // The handle must end before close() removes the connection.
        QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), m_connectionName);
        m_open = true;
        db.setDatabaseName(path);
        if (db.open()) {
            QSqlQuery pragma(db);
            if (!pragma.exec(QStringLiteral("PRAGMA journal_mode = WAL")) || !pragma.exec(QStringLiteral("PRAGMA synchronous = NORMAL"))) {
                m_lastError = pragma.lastError().text();
            } else {
                ready = applyMigrations(db, applicationMigrationDirectory(), &m_lastError);
            }
        } else {
            m_lastError = db.lastError().text();
        }
    }
    if (!ready) {
        close();
    }
    return ready;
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
    if (query.exec(QStringLiteral("SELECT id, base_url, user_name, plain_http_confirmed_url, name FROM profile ORDER BY rowid"))) {
        while (query.next()) {
            result.append(ServerProfile{QUrl(query.value(1).toString()),
                                        query.value(2).toString(),
                                        query.value(0).toString(),
                                        QUrl(query.value(3).toString()),
                                        query.value(4).toString()});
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
    query.prepare(QStringLiteral("INSERT INTO profile(id, base_url, user_name, plain_http_confirmed_url, name) VALUES(?, ?, ?, ?, ?) "
                                 "ON CONFLICT(id) DO UPDATE SET base_url = excluded.base_url, user_name = excluded.user_name, "
                                 "plain_http_confirmed_url = excluded.plain_http_confirmed_url, name = excluded.name"));
    query.addBindValue(profile.id);
    query.addBindValue(profile.baseUrl.toString(QUrl::FullyEncoded));
    query.addBindValue(profile.userName);
    query.addBindValue(profile.plainHttpConfirmedUrl.toString(QUrl::FullyEncoded));
    query.addBindValue(profile.name);
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return false;
    }
    return true;
}

bool ProfileStore::remove(const QString &id)
{
    // The plays that wait for the server of this profile have no use without the profile.
    QSqlDatabase db = QSqlDatabase::database(m_connectionName, false);
    if (!db.transaction()) {
        m_lastError = db.lastError().text();
        return false;
    }
    bool ok = true;
    for (const QString &statement : {QStringLiteral("DELETE FROM scrobble WHERE profile_id = ?"), QStringLiteral("DELETE FROM profile WHERE id = ?")}) {
        QSqlQuery query(db);
        query.prepare(statement);
        query.addBindValue(id);
        if (!query.exec()) {
            m_lastError = query.lastError().text();
            ok = false;
            break;
        }
    }
    if (!ok) {
        db.rollback();
        return false;
    }
    if (!db.commit()) {
        m_lastError = db.lastError().text();
        return false;
    }
    return true;
}
} // namespace Araeplay
