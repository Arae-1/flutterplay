// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The enums of the Rust objects as QML sees them. The method is described in rust/crates/flutterplay-desktop/src/qt_support/mod.rs and used
// in src/ui/autotests/probe/probetypes.h: a Rust "qenum" has a name that is unique in all of C++ (BackendState), and QML shall see the bare
// name (Backend.State, OfflineMode.State). A small QObject class holds the enum with the bare name. The registration of the Rust type
// names the class with QML_EXTENDED. The static_asserts tie the values of the class to the values of the Rust enum.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_browser.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/listening_stats.cxxqt.h"
#include "flutterplay_desktop/src/offline.cxxqt.h"
#include "flutterplay_desktop/src/search.cxxqt.h"
#include "flutterplay_desktop/src/sleep_timer.cxxqt.h"
#include "flutterplay_desktop/src/visualiser.cxxqt.h"

#include <QObject>

namespace Flutterplay
{
/// The enums of Backend as QML sees them.
class BackendEnums : public QObject
{
    Q_OBJECT

public:
    enum State {
        NoServer,
        Connecting,
        Ready,
    };
    Q_ENUM(State)

    explicit BackendEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

/// The enums of OfflineMode as QML sees them.
class OfflineModeEnums : public QObject
{
    Q_OBJECT

public:
    enum State {
        Online,
        OfflineManual,
        OfflineAutomatic,
    };
    Q_ENUM(State)

    explicit OfflineModeEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

/// The enums of PlaybackModes as QML sees them.
class PlaybackModesEnums : public QObject
{
    Q_OBJECT

public:
    enum ShuffleStyle {
        ShuffleRandom,
        ShuffleByAlbum,
        ShuffleWeighted,
    };
    Q_ENUM(ShuffleStyle)

    explicit PlaybackModesEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(BackendEnums::NoServer) == int(Backend::BackendState::NoServer));
static_assert(int(BackendEnums::Connecting) == int(Backend::BackendState::Connecting));
static_assert(int(BackendEnums::Ready) == int(Backend::BackendState::Ready));
static_assert(int(OfflineModeEnums::Online) == int(Rust::OfflineMode::OfflineModeState::Online));
static_assert(int(OfflineModeEnums::OfflineManual) == int(Rust::OfflineMode::OfflineModeState::OfflineManual));
static_assert(int(OfflineModeEnums::OfflineAutomatic) == int(Rust::OfflineMode::OfflineModeState::OfflineAutomatic));
/// The enums of PlayQueueModel as QML sees them.
class PlayQueueModelEnums : public QObject
{
    Q_OBJECT

public:
    enum RepeatMode {
        RepeatOff,
        RepeatAll,
        RepeatOne,
    };
    Q_ENUM(RepeatMode)

    explicit PlayQueueModelEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(PlayQueueModelEnums::RepeatOff) == int(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOff));
static_assert(int(PlayQueueModelEnums::RepeatAll) == int(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatAll));
static_assert(int(PlayQueueModelEnums::RepeatOne) == int(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne));

static_assert(int(PlaybackModesEnums::ShuffleRandom) == int(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleRandom));
static_assert(int(PlaybackModesEnums::ShuffleByAlbum) == int(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleByAlbum));
static_assert(int(PlaybackModesEnums::ShuffleWeighted) == int(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleWeighted));
class SearchEnums : public QObject
{
    Q_OBJECT

public:
    enum State {
        Idle,
        Searching,
        Done,
        Failed,
    };
    Q_ENUM(State)

    explicit SearchEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(SearchEnums::Idle) == int(Rust::Search::SearchState::Idle));
static_assert(int(SearchEnums::Searching) == int(Rust::Search::SearchState::Searching));
static_assert(int(SearchEnums::Done) == int(Rust::Search::SearchState::Done));
static_assert(int(SearchEnums::Failed) == int(Rust::Search::SearchState::Failed));
/// The enums of ListeningStats as QML sees them.
class ListeningStatsEnums : public QObject
{
    Q_OBJECT

public:
    enum Period {
        AllTime,
        Last7Days,
        Last30Days,
        Last365Days,
    };
    Q_ENUM(Period)

    explicit ListeningStatsEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(ListeningStatsEnums::AllTime) == int(Rust::ListeningStats::ListeningStatsPeriod::AllTime));
static_assert(int(ListeningStatsEnums::Last7Days) == int(Rust::ListeningStats::ListeningStatsPeriod::Last7Days));
static_assert(int(ListeningStatsEnums::Last30Days) == int(Rust::ListeningStats::ListeningStatsPeriod::Last30Days));
static_assert(int(ListeningStatsEnums::Last365Days) == int(Rust::ListeningStats::ListeningStatsPeriod::Last365Days));

/// The enums of SleepTimer as QML sees them.
class SleepTimerEnums : public QObject
{
    Q_OBJECT

public:
    enum Mode {
        Off,
        Time,
        EndOfSong,
        EndOfAlbum,
        EndOfQueue,
    };
    Q_ENUM(Mode)

    explicit SleepTimerEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(SleepTimerEnums::Off) == int(Rust::SleepTimer::SleepTimerMode::Off));
static_assert(int(SleepTimerEnums::Time) == int(Rust::SleepTimer::SleepTimerMode::Time));
static_assert(int(SleepTimerEnums::EndOfSong) == int(Rust::SleepTimer::SleepTimerMode::EndOfSong));
static_assert(int(SleepTimerEnums::EndOfAlbum) == int(Rust::SleepTimer::SleepTimerMode::EndOfAlbum));
static_assert(int(SleepTimerEnums::EndOfQueue) == int(Rust::SleepTimer::SleepTimerMode::EndOfQueue));

/// The enums of the Rust object VisualiserController as QML sees them.
class VisualiserEnums : public QObject
{
    Q_OBJECT

public:
    enum ColourMode {
        ThemeColour,
        CustomColour,
        CustomGradient,
        AlbumPalette,
        Spectrum,
        EnergyReactive,
    };
    Q_ENUM(ColourMode)

    enum GradientMode {
        NoGradient,
        Vertical,
        PerBar,
        Horizontal,
        Radial,
    };
    Q_ENUM(GradientMode)

    enum Symmetry {
        NoSymmetry,
        CenterOut,
        EdgesIn,
        Reversed,
    };
    Q_ENUM(Symmetry)

    enum IdleStyle {
        Hidden,
        Baseline,
        Dots,
    };
    Q_ENUM(IdleStyle)

    explicit VisualiserEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(VisualiserEnums::ThemeColour) == int(Rust::VisualiserController::VisualiserControllerColourMode::ThemeColour));
static_assert(int(VisualiserEnums::CustomColour) == int(Rust::VisualiserController::VisualiserControllerColourMode::CustomColour));
static_assert(int(VisualiserEnums::CustomGradient) == int(Rust::VisualiserController::VisualiserControllerColourMode::CustomGradient));
static_assert(int(VisualiserEnums::AlbumPalette) == int(Rust::VisualiserController::VisualiserControllerColourMode::AlbumPalette));
static_assert(int(VisualiserEnums::Spectrum) == int(Rust::VisualiserController::VisualiserControllerColourMode::Spectrum));
static_assert(int(VisualiserEnums::EnergyReactive) == int(Rust::VisualiserController::VisualiserControllerColourMode::EnergyReactive));

/// The enums of the Rust object Offline (the C++ class OfflineController) as QML sees them. The Rust enums have unique names
/// (OfflinePinKind, OfflineItemState, OfflineProblem; section 58 of RUST_PLAN.md).
class OfflineControllerEnums : public QObject
{
    Q_OBJECT

public:
    enum Kind {
        Song,
        Album,
        Playlist,
    };
    Q_ENUM(Kind)

    enum ItemState {
        NotPinned,
        Waiting,
        Downloading,
        Ready,
        Failed,
    };
    Q_ENUM(ItemState)

    enum Problem {
        NoProblem,
        FolderMissing,
        DiskFull,
        WriteError,
    };
    Q_ENUM(Problem)

    explicit OfflineControllerEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(OfflineControllerEnums::Song) == int(Rust::OfflineController::OfflineControllerKind::Song));
static_assert(int(OfflineControllerEnums::Album) == int(Rust::OfflineController::OfflineControllerKind::Album));
static_assert(int(OfflineControllerEnums::Playlist) == int(Rust::OfflineController::OfflineControllerKind::Playlist));
static_assert(int(OfflineControllerEnums::NotPinned) == int(Rust::OfflineController::OfflineControllerItemState::NotPinned));
static_assert(int(OfflineControllerEnums::Waiting) == int(Rust::OfflineController::OfflineControllerItemState::Waiting));
static_assert(int(OfflineControllerEnums::Downloading) == int(Rust::OfflineController::OfflineControllerItemState::Downloading));
static_assert(int(OfflineControllerEnums::Ready) == int(Rust::OfflineController::OfflineControllerItemState::Ready));
static_assert(int(OfflineControllerEnums::Failed) == int(Rust::OfflineController::OfflineControllerItemState::Failed));
static_assert(int(OfflineControllerEnums::NoProblem) == int(Rust::OfflineController::OfflineControllerProblem::NoProblem));
static_assert(int(OfflineControllerEnums::FolderMissing) == int(Rust::OfflineController::OfflineControllerProblem::FolderMissing));
static_assert(int(OfflineControllerEnums::DiskFull) == int(Rust::OfflineController::OfflineControllerProblem::DiskFull));
static_assert(int(OfflineControllerEnums::WriteError) == int(Rust::OfflineController::OfflineControllerProblem::WriteError));

/// The enums of GroupBrowser as QML sees them.
class GroupBrowserEnums : public QObject
{
    Q_OBJECT

public:
    enum class Availability {
        Joinable,
        VersionMismatch,
        Locked,
    };
    Q_ENUM(Availability)

    explicit GroupBrowserEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(GroupBrowserEnums::Availability::Joinable) == int(Rust::GroupBrowser::GroupBrowserAvailability::Joinable));
static_assert(int(GroupBrowserEnums::Availability::VersionMismatch) == int(Rust::GroupBrowser::GroupBrowserAvailability::VersionMismatch));
static_assert(int(GroupBrowserEnums::Availability::Locked) == int(Rust::GroupBrowser::GroupBrowserAvailability::Locked));

/// The enums of GroupPlayback as QML sees them.
class GroupPlaybackEnums : public QObject
{
    Q_OBJECT

public:
    enum class Role {
        None,
        Host,
        Member,
    };
    Q_ENUM(Role)

    explicit GroupPlaybackEnums(QObject *parent = nullptr)
        : QObject(parent)
    {
    }
};

static_assert(int(GroupPlaybackEnums::Role::None) == int(Rust::GroupPlayback::GroupPlaybackRole::None));
static_assert(int(GroupPlaybackEnums::Role::Host) == int(Rust::GroupPlayback::GroupPlaybackRole::Host));
static_assert(int(GroupPlaybackEnums::Role::Member) == int(Rust::GroupPlayback::GroupPlaybackRole::Member));
} // namespace Flutterplay
