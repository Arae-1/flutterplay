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
    QString id{};
    /// The address for which the user confirmed a connection without encryption. Empty when there is no confirmation.
    /// A confirmation counts only for this exact address. A profile with another address needs a new confirmation.
    QUrl plainHttpConfirmedUrl{};
    /// The name that the user gave to the server. Empty when the user gave none.
    QString name{};

    /// The name for the user interface: the name of the user, else the host of the address, else the address.
    QString displayName() const;

    /// True when the address uses a scheme and a host that the clients can use.
    bool isValid() const;

    /// True when the address uses http. The user interface shows a warning for these profiles.
    bool usesPlainHttp() const;

    /// True when the address uses http and the user has not confirmed this address.
    bool needsPlainHttpConfirmation() const;

    /// Record that the user confirmed the connection without encryption to the current address.
    void confirmPlainHttp();
};
} // namespace Araeplay
