// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/texts.h"

#include <KLocalizedString>

namespace Flutterplay::Shim
{
// The order of the cases is the order of the enum "Text" in rust/crates/flutterplay-desktop-logic/src/backend.rs.
QString text(std::uint8_t id, const QString &detail, std::int32_t number)
{
    switch (id) {
    case 0:
        return i18nc("@info", "Cannot reach the server: %1", detail);
    case 1:
        return i18nc("@info", "The certificate of the server is not trusted: %1", detail);
    case 2:
        return i18nc("@info", "The server does not answer with HTTPS. Try http:// instead.");
    case 3:
        return i18nc("@info", "Secure connection failed: %1", detail);
    case 4:
        return i18nc("@info", "The server may need HTTPS. Try https:// instead.");
    case 5:
        return i18nc("@info", "The server refused the user name or the password.");
    case 6:
        return i18nc("@info", "The server answered with the error %1.", number);
    case 7:
        return i18nc("@info", "The server reported an error: %1", detail);
    case 8:
        return i18nc("@info", "The answer of the server is not valid. Check that the address is the one of a Navidrome server.");
    case 9:
        return i18nc("@info", "The library cache failed: %1", detail);
    case 10:
        return i18nc("@info", "The application is offline.");
    case 11:
        return i18nc("@info", "The application database cannot be opened: %1", detail);
    case 12:
        return i18nc("@info", "The password of this server is not saved. Enter it to sign in.");
    case 13:
        return i18nc("@info", "The saved password cannot be read from the wallet: %1", detail);
    case 14:
        return i18nc("@info", "The password could not be saved in the wallet: %1", detail);
    case 15:
        return i18nc("@info", "Enter the address of the server and the user name. The address starts with http:// or https://.");
    case 16:
        return i18nc("@info", "Enter the password.");
    case 17:
        return i18nc("@info", "The server profile cannot be saved: %1", detail);
    case 18:
        return i18nc("@info", "The folder %1 cannot be created.", detail);
    case 19:
        return i18nc("@info", "The library cache cannot be opened: %1", detail);
    case 20:
        return i18nc("@info",
                     "The server cannot be reached, and there is no copy of its library on this computer yet. Check the connection and sign in again.");
    case 21:
        return detail;
    case 22:
        return i18nc("@info:status", "Checking for changes…");
    case 23:
        return i18nc("@info:status", "Reading artists…");
    case 24:
        return i18nc("@info:status", "Reading albums…");
    case 25:
        return i18nc("@info:status", "Reading songs…");
    case 26:
        return i18nc("@info:status", "Reading genres…");
    case 27:
        return i18nc("@info:status", "Reading playlists…");
    case 28:
        return i18nc("@info:status", "Reading favorites…");
    default:
        return {};
    }
}

QString notifierPlaybackFailedTitle()
{
    return i18nc("@title:notification", "Playback failed");
}

QString notifierChangeNotSavedTitle()
{
    return i18nc("@title:notification", "The change was not saved");
}

QString notifierServerDidNotAnswerTitle()
{
    return i18nc("@title:notification", "The server did not answer");
}

QString notifierCannotPlayText(const QString &detail)
{
    return i18nc("@info", "This song cannot be played: %1", detail);
}

QString notifierStarFailedText(bool starred, const QString &name, const QString &reason)
{
    return starred ? i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be added to the favorites: %2", name, reason)
                   : i18nc("@info %1 is the name of a song, an album, or an artist; %2 is the reason", "\"%1\" could not be removed from the favorites: %2", name, reason);
}

QString notifierRatingFailedText(const QString &name, const QString &reason)
{
    return i18nc("@info %1 is the name of a song; %2 is the reason", "The rating of \"%1\" could not be saved: %2", name, reason);
}

QString trayPlayText()
{
    return i18nc("@action:inmenu", "Play");
}

QString trayPauseText()
{
    return i18nc("@action:inmenu", "Pause");
}

QString trayNextText()
{
    return i18nc("@action:inmenu", "Next");
}

QString trayPreviousText()
{
    return i18nc("@action:inmenu", "Previous");
}

QString trayShowWindowText()
{
    return i18nc("@action:inmenu", "Show Flutterplay");
}

QString trayHideWindowText()
{
    return i18nc("@action:inmenu", "Hide Flutterplay");
}

QString trayMiniPlayerText()
{
    return i18nc("@action:inmenu", "Mini player");
}

QString traySettingsText()
{
    return i18nc("@action:inmenu", "Settings");
}

QString trayQuitText()
{
    return i18nc("@action:inmenu", "Quit");
}

QString trayPlayingText()
{
    return i18nc("@info:tooltip playback state", "Playing");
}

QString trayPausedText()
{
    return i18nc("@info:tooltip playback state", "Paused");
}

QString trayArtistAndStateText(const QString &artist, const QString &state)
{
    return i18nc("@info:tooltip artist and playback state", "%1 · %2", artist, state);
}

QString globalShortcutLabel(const QString &id)
{
    if (id == QLatin1String("playPause")) {
        return i18nc("@action", "Play/Pause");
    }
    if (id == QLatin1String("next")) {
        return i18nc("@action", "Next Song");
    }
    if (id == QLatin1String("previous")) {
        return i18nc("@action", "Previous Song");
    }
    if (id == QLatin1String("stop")) {
        return i18nc("@action", "Stop");
    }
    if (id == QLatin1String("volumeUp")) {
        return i18nc("@action", "Volume Up");
    }
    if (id == QLatin1String("volumeDown")) {
        return i18nc("@action", "Volume Down");
    }
    if (id == QLatin1String("speedUp")) {
        return i18nc("@action", "Speed Up");
    }
    if (id == QLatin1String("speedDown")) {
        return i18nc("@action", "Speed Down");
    }
    if (id == QLatin1String("showWindow")) {
        return i18nc("@action", "Show Flutterplay");
    }
    if (id == QLatin1String("showMiniPlayer")) {
        return i18nc("@action", "Show Mini Player");
    }
    if (id == QLatin1String("sleepTimer")) {
        return i18nc("@action", "Sleep Timer");
    }
    return {};
}
} // namespace Flutterplay::Shim
