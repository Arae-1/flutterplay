// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object RadioStations (the msgids of radiostations.cpp, the same contexts), and the QVariant of a station
// (the value that the C++ class returns from item()). The rules are in flutterplay_desktop_logic::radio.

#include <QString>
#include <QVariant>

namespace Flutterplay::Shim
{
/// The error of a write or a play in offline mode.
QString radioOfflineText();
/// The text when a station cannot play because the device is in a group.
QString radioInGroupText();
/// The error of a station with a missing name or a missing stream address.
QString radioMissingInputText();
/// The error of a home page address that is not valid.
QString radioHomePageText();
/// The error of a stream address that is not valid.
QString radioAddressText();
/// The message after a station is added.
QString radioAddedText();
/// The message after a station is changed.
QString radioUpdatedText();
/// The message after a station is deleted.
QString radioDeletedText();
/// The station as an InternetRadioStation value.
QVariant radioStationValue(const QString &id, const QString &name, const QString &streamUrl, const QString &homePageUrl, const QString &coverArtId);
} // namespace Flutterplay::Shim
