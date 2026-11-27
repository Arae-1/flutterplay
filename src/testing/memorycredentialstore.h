// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "integration/credentialstore.h"

#include <QHash>

namespace Flutterplay::Testing
{
/// A credential store in memory for tests. It never touches the desktop wallet.
class MemoryCredentialStore : public CredentialStore
{
public:
    using CredentialStore::CredentialStore;

    /// When set, every call fails with this text.
    QString failure;
    QHash<QString, QString> passwords;

    void readPassword(const QString &key, QObject *context, Callback done) override
    {
        CredentialResult result;
        if (!failure.isEmpty()) {
            result.status = CredentialResult::Status::Failed;
            result.error = failure;
        } else if (!passwords.contains(key)) {
            result.status = CredentialResult::Status::NotFound;
        } else {
            result.password = passwords.value(key);
        }
        reply(context, std::move(done), result);
    }

    void writePassword(const QString &key, const QString &password, QObject *context, Callback done) override
    {
        CredentialResult result;
        if (!failure.isEmpty()) {
            result.status = CredentialResult::Status::Failed;
            result.error = failure;
        } else {
            passwords.insert(key, password);
        }
        reply(context, std::move(done), result);
    }

    void deletePassword(const QString &key, QObject *context, Callback done) override
    {
        CredentialResult result;
        if (!failure.isEmpty()) {
            result.status = CredentialResult::Status::Failed;
            result.error = failure;
        } else {
            passwords.remove(key);
        }
        reply(context, std::move(done), result);
    }

private:
    static void reply(QObject *context, Callback done, CredentialResult result)
    {
        QMetaObject::invokeMethod(
            context,
            [done = std::move(done), result = std::move(result)]() {
                done(result);
            },
            Qt::QueuedConnection);
    }
};
} // namespace Flutterplay::Testing
