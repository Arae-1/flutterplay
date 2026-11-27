// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QLoggingCategory>
#include <QString>

/// Trace of the start of a song. The category is off by default. Each line has the milliseconds since the request and the id of the song.
Q_DECLARE_LOGGING_CATEGORY(startLog)

namespace Flutterplay
{
/// The steps of the start of a song. A request begins with begin(). Each step writes one line when the category "flutterplay.start" has the
/// level debug. A step writes at most one line for each request.
///
/// All functions must run in the thread of the user interface. The functions do nothing when the category is off.
/// The arguments of a call can need work (for example a string). Check enabled() before such a call.
class StartTrace
{
public:
    /// Why the song starts.
    enum class Reason {
        Click, ///< The user plays a list or a song.
        Next,
        Previous,
        Auto, ///< The song before it ended, or the queue asks for more songs.
        Jump, ///< The user plays a row of the queue.
        Group, ///< The group starts the song.
    };

    enum class Step {
        QueueChanged, ///< The play queue finished a change of its rows.
        CurrentSongChanged, ///< The controller sent currentSongChanged().
        Loadfile, ///< The player sent the command "loadfile" to mpv.
        MpvStartFile, ///< mpv sent the event "start-file".
        MpvFileLoaded, ///< mpv sent the event "file-loaded".
        FirstAudio, ///< mpv sent the event "playback-restart". The audio is ready.
        BarUpdated, ///< The bar of the user interface got the new song.
        FirstFrame, ///< The window showed the first frame after the bar update.
        CoverShown, ///< The cover image of the bar is loaded.
        NotificationSent, ///< The application sent the notification of the song.
    };

    /// True when the trace is on. This is one check of the category.
    static bool enabled()
    {
        return startLog().isDebugEnabled();
    }

    /// Begin the request of a song and start the clock. An earlier request is over.
    /// "playerLoads" is true when the player has the file of the song already, so the request gets no load command.
    static void begin(Reason reason, const QString &songId, bool playerLoads = false);
    /// True when a request is open and no load command was sent for it.
    static bool awaitsLoad();
    /// Write the line of a step. "detail" is added to the line. Return true when the line was written.
    static bool step(Step step, const QString &detail = QString());
};
} // namespace Flutterplay
