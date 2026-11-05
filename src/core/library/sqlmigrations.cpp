// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/sqlmigrations.h"

#include <QDir>
#include <QFile>
#include <QSqlError>
#include <QSqlQuery>

namespace Araeplay
{
namespace
{
QStringList statementsOf(const QString &script)
{
    QStringList lines;
    for (const QString &line : script.split(QLatin1Char('\n'))) {
        if (!line.trimmed().startsWith(QLatin1String("--"))) {
            lines.append(line);
        }
    }
    QStringList statements;
    for (const QString &statement : lines.join(QLatin1Char('\n')).split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
        if (!statement.trimmed().isEmpty()) {
            statements.append(statement);
        }
    }
    return statements;
}

bool runStatement(QSqlDatabase database, const QString &sql, QString *error)
{
    QSqlQuery query(database);
    if (!query.exec(sql)) {
        *error = query.lastError().text();
        return false;
    }
    return true;
}
} // namespace

QString applicationMigrationDirectory()
{
    return QStringLiteral(":/araeplay/library/profile_migrations");
}

bool applyMigrations(QSqlDatabase database, const QString &resourceDirectory, QString *error)
{
    QSqlQuery versionQuery(database);
    if (!versionQuery.exec(QStringLiteral("PRAGMA user_version")) || !versionQuery.next()) {
        *error = versionQuery.lastError().text();
        return false;
    }
    const int currentVersion = versionQuery.value(0).toInt();
    versionQuery.finish();

    const QStringList migrations = QDir(resourceDirectory).entryList({QStringLiteral("*.sql")}, QDir::Files, QDir::Name);
    if (currentVersion > migrations.size()) {
        *error = QStringLiteral("The database has schema version %1. This program knows version %2.").arg(currentVersion).arg(migrations.size());
        return false;
    }

    for (int index = currentVersion; index < migrations.size(); ++index) {
        QFile file(resourceDirectory + QLatin1Char('/') + migrations.at(index));
        if (!file.open(QIODevice::ReadOnly)) {
            *error = QStringLiteral("Cannot read the migration %1.").arg(migrations.at(index));
            return false;
        }
        const QStringList statements = statementsOf(QString::fromUtf8(file.readAll()));

        if (!database.transaction()) {
            *error = database.lastError().text();
            return false;
        }
        bool ok = true;
        for (const QString &statement : statements) {
            ok = ok && runStatement(database, statement, error);
        }
        // PRAGMA user_version does not accept a bound value.
        ok = ok && runStatement(database, QStringLiteral("PRAGMA user_version = %1").arg(index + 1), error);
        if (!ok) {
            database.rollback();
            return false;
        }
        if (!database.commit()) {
            *error = database.lastError().text();
            return false;
        }
    }
    return true;
}
} // namespace Araeplay
