// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/serverprofile.h"

namespace Araeplay
{
bool ServerProfile::isValid() const
{
    const bool schemeIsSupported = usesPlainHttp() || baseUrl.scheme() == QLatin1String("https");
    return schemeIsSupported && !baseUrl.host().isEmpty() && !userName.isEmpty();
}

QString ServerProfile::displayName() const
{
    if (!name.isEmpty()) {
        return name;
    }
    return baseUrl.host().isEmpty() ? baseUrl.toString() : baseUrl.host();
}

bool ServerProfile::usesPlainHttp() const
{
    return baseUrl.scheme() == QLatin1String("http");
}

bool ServerProfile::needsPlainHttpConfirmation() const
{
    return usesPlainHttp() && plainHttpConfirmedUrl != baseUrl;
}

void ServerProfile::confirmPlainHttp()
{
    plainHttpConfirmedUrl = baseUrl;
}
} // namespace Araeplay
