// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/radio.h"

#include "ui/shim/recordsdata.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
QString radioOfflineText()
{
    return i18nc("@info:status", "Not available in offline mode");
}

QString radioInGroupText()
{
    return i18nc("@info:status", "Not available in a group");
}

QString radioMissingInputText()
{
    return i18nc("@info:status", "Enter a station name and a valid stream address.");
}

QString radioHomePageText()
{
    return i18nc("@info:status", "The homepage address is not valid.");
}

QString radioAddressText()
{
    return i18nc("@info:status", "The stream address is not valid.");
}

QString radioAddedText()
{
    return i18nc("@info", "Radio station added.");
}

QString radioUpdatedText()
{
    return i18nc("@info", "Radio station updated.");
}

QString radioDeletedText()
{
    return i18nc("@info", "Radio station deleted.");
}

QVariant radioStationValue(const QString &id, const QString &name, const QString &streamUrl, const QString &homePageUrl, const QString &coverArtId)
{
    InternetRadioStation station;
    station.id = id;
    station.name = name;
    station.streamUrl = streamUrl;
    station.homePageUrl = homePageUrl;
    station.coverArtId = coverArtId;
    return QVariant::fromValue(station);
}
} // namespace Flutterplay::Shim
