// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/credentialstore.h"

#include <qt6keychain/keychain.h>

namespace Flutterplay
{
namespace
{
CredentialResult resultOf(const QKeychain::Job &job)
{
    CredentialResult result;
    switch (job.error()) {
    case QKeychain::NoError:
        result.status = CredentialResult::Status::Ok;
        break;
    case QKeychain::EntryNotFound:
        result.status = CredentialResult::Status::NotFound;
        break;
    default:
        result.status = CredentialResult::Status::Failed;
        result.error = job.errorString();
        break;
    }
    return result;
}

/// Start a job. "prepare" sets the job up. "fill" reads the outcome of the job into the result.
/// The job is deleted when it ends. The callback runs in the thread of the context object.
template<typename Job, typename Prepare, typename Fill>
void startJob(const QString &key, QObject *context, CredentialStore::Callback done, Prepare prepare, Fill fill)
{
    auto *job = new Job(KeychainCredentialStore::serviceName());
    job->setAutoDelete(true);
    job->setKey(key);
    // Never use the insecure fallback: it writes the password into a plain settings file.
    job->setInsecureFallback(false);
    prepare(job);
    QObject::connect(job, &QKeychain::Job::finished, context, [done = std::move(done), fill = std::move(fill)](QKeychain::Job *finishedJob) {
        CredentialResult result = resultOf(*finishedJob);
        fill(static_cast<Job *>(finishedJob), result);
        done(std::move(result));
    });
    job->start();
}
} // namespace

QString KeychainCredentialStore::serviceName()
{
    return QStringLiteral("flutterplay");
}

void KeychainCredentialStore::readPassword(const QString &key, QObject *context, Callback done)
{
    startJob<QKeychain::ReadPasswordJob>(
        key,
        context,
        std::move(done),
        [](QKeychain::ReadPasswordJob *) {},
        [](QKeychain::ReadPasswordJob *job, CredentialResult &result) {
            if (result.status == CredentialResult::Status::Ok) {
                result.password = job->textData();
            }
        });
}

void KeychainCredentialStore::writePassword(const QString &key, const QString &password, QObject *context, Callback done)
{
    startJob<QKeychain::WritePasswordJob>(
        key,
        context,
        std::move(done),
        [&password](QKeychain::WritePasswordJob *job) {
            job->setTextData(password);
        },
        [](QKeychain::WritePasswordJob *, CredentialResult &) {});
}

void KeychainCredentialStore::deletePassword(const QString &key, QObject *context, Callback done)
{
    startJob<QKeychain::DeletePasswordJob>(
        key,
        context,
        std::move(done),
        [](QKeychain::DeletePasswordJob *) {},
        [](QKeychain::DeletePasswordJob *, CredentialResult &result) {
            // A password that is not there is already deleted.
            if (result.status == CredentialResult::Status::NotFound) {
                result.status = CredentialResult::Status::Ok;
            }
        });
}
} // namespace Flutterplay
