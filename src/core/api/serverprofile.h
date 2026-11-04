// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>
#include <QUrl>

namespace Araeplay
{
/// Connection settings of one Navidrome server. The password is not part of this type.
/// The credential store keeps the password.
struct ServerProfile {
    QUrl baseUrl;
    QString userName;
    /// Identifier of the stored profile. It names the data directory and the credential entry.
    /// Empty until the profile store saves the profile.
    QString id;

    /// True when the address uses a scheme and a host that the clients can use.
    bool isValid() const;

    /// True when the address uses http. The user interface shows a warning for these profiles.
    bool usesPlainHttp() const;
};
} // namespace Araeplay
