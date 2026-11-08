// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/scrobble/scrobblestore.h"

#include "core/library/sqlmigrations.h"

#include <QSqlDatabase>
#include <QSqlError>
#include <QSqlQuery>
#include <QUuid>

namespace Araeplay
{
ScrobbleStore::ScrobbleStore()
    : m_connectionName(QStringLiteral("araeplay-scrobbles-") + QUuid::createUuid().toString(QUuid::WithoutBraces))
{
}

ScrobbleStore::~ScrobbleStore()
{
    close();
}

bool ScrobbleStore::open(const QString &path)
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

void ScrobbleStore::close()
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

qint64 ScrobbleStore::add(const QString &profileId, const QString &songId, qint64 playedAtMs)
{
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("INSERT INTO scrobble(profile_id, song_id, played_at) VALUES(?, ?, ?)"));
    query.addBindValue(profileId);
    query.addBindValue(songId);
    query.addBindValue(playedAtMs);
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return 0;
    }
    return query.lastInsertId().toLongLong();
}

QList<PendingScrobble> ScrobbleStore::pending(const QString &profileId, int limit) const
{
    QList<PendingScrobble> result;
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("SELECT id, song_id, played_at FROM scrobble WHERE profile_id = ? ORDER BY id LIMIT ?"));
    query.addBindValue(profileId);
    query.addBindValue(limit);
    if (query.exec()) {
        while (query.next()) {
            result.append({query.value(0).toLongLong(), query.value(1).toString(), query.value(2).toLongLong()});
        }
    }
    return result;
}

int ScrobbleStore::count(const QString &profileId) const
{
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("SELECT COUNT(*) FROM scrobble WHERE profile_id = ?"));
    query.addBindValue(profileId);
    return query.exec() && query.next() ? query.value(0).toInt() : 0;
}

bool ScrobbleStore::remove(qint64 id)
{
    QSqlQuery query(QSqlDatabase::database(m_connectionName, false));
    query.prepare(QStringLiteral("DELETE FROM scrobble WHERE id = ?"));
    query.addBindValue(id);
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return false;
    }
    return true;
}
} // namespace Araeplay
