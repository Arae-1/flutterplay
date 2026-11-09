// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlineerror.h"

#include <array>
#include <utility>

namespace Araeplay
{
namespace
{
using Code = OfflineError::Code;

constexpr std::array<std::pair<Code, const char *>, 12> kKeys{{
    {Code::Unknown, "unknown"},
    {Code::DiskFull, "disk-full"},
    {Code::WriteError, "write-error"},
    {Code::HttpError, "http-error"},
    {Code::ServerError, "server-error"},
    {Code::RefusedBody, "refused-body"},
    {Code::TooSmall, "too-small"},
    {Code::Network, "network"},
    {Code::Truncated, "truncated"},
    {Code::Cancelled, "cancelled"},
    {Code::NotInLibrary, "not-in-library"},
    {Code::Database, "database"},
}};
} // namespace

QString OfflineError::key() const
{
    if (m_code == Code::None) {
        return {};
    }
    QString name = QStringLiteral("unknown");
    for (const auto &[code, text] : kKeys) {
        if (code == m_code) {
            name = QLatin1String(text);
        }
    }
    return m_code == Code::HttpError && m_status > 0 ? name + QLatin1Char(':') + QString::number(m_status) : name;
}

OfflineError OfflineError::fromKey(const QString &key)
{
    if (key.isEmpty()) {
        return {};
    }
    const qsizetype colon = key.indexOf(QLatin1Char(':'));
    const QString name = colon < 0 ? key : key.left(colon);
    for (const auto &[code, text] : kKeys) {
        if (name == QLatin1String(text)) {
            bool ok = false;
            const int status = colon < 0 ? 0 : key.mid(colon + 1).toInt(&ok);
            return OfflineError(code, ok ? status : 0);
        }
    }
    return OfflineError(Code::Unknown);
}
} // namespace Araeplay
