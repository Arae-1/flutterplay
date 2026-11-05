// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QSqlDatabase>
#include <QString>

namespace Araeplay
{
/// Bring the schema of an open SQLite database to the newest version.
///
/// The migrations are SQL files in a resource directory. The file names give the order, for example
/// "0001_initial.sql". The number of applied files is the version, which the database keeps in
/// "PRAGMA user_version". Each file runs in one transaction. A file may hold only statements
/// that end with ";" and comment lines that start with "--".
///
/// Return false when a migration fails or when the database is newer than the files. Then
/// "error" holds the reason.
bool applyMigrations(QSqlDatabase database, const QString &resourceDirectory, QString *error);

/// The resource directory of the migrations of the application database (app.sqlite). The profile store and the
/// scrobble queue keep their tables in this database, and both bring it to the newest version.
QString applicationMigrationDirectory();
} // namespace Araeplay
