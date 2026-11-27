// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>

#include <functional>

namespace Flutterplay
{
/// The outcome of a credential store call.
struct CredentialResult {
    enum class Status {
        Ok,
        NotFound, ///< The store has no password for the key.
        Failed, ///< The store is not available or refused the call.
    };

    Status status = Status::Ok;
    QString password; ///< Set by a successful read.
    QString error; ///< The text of the error from the store, in English. Set when the status is Failed.
};

/// A place for the passwords of the server profiles. The key is the id of the profile.
/// All calls are asynchronous. The callback runs on the thread of the context object.
class CredentialStore : public QObject
{
    Q_OBJECT

public:
    using Callback = std::function<void(CredentialResult)>;

    using QObject::QObject;

    virtual void readPassword(const QString &key, QObject *context, Callback done) = 0;
    virtual void writePassword(const QString &key, const QString &password, QObject *context, Callback done) = 0;
    /// Delete the password. A key without a password counts as success.
    virtual void deletePassword(const QString &key, QObject *context, Callback done) = 0;
};

/// The credential store of the desktop: KWallet or another Secret Service through QtKeychain.
/// The class never falls back to an insecure place. A failed store call is reported to the caller.
class KeychainCredentialStore : public CredentialStore
{
    Q_OBJECT

public:
    /// The service name groups the entries of the application in the wallet.
    static QString serviceName();

    using CredentialStore::CredentialStore;

    void readPassword(const QString &key, QObject *context, Callback done) override;
    void writePassword(const QString &key, const QString &password, QObject *context, Callback done) override;
    void deletePassword(const QString &key, QObject *context, Callback done) override;
};
} // namespace Flutterplay
