// SPDX-License-Identifier: GPL-3.0-or-later
// The contract test of the QML types. It makes no network call.
//
// Each QML type has a file "contracts/<C++ class>.json". The file holds what QML sees of the type: the registration (name, singleton, creatable),
// the properties, the signals, the methods, the enums, and the roles of a model. The test compares the type that qmltypes.h registers with its file.
// While a type is a C++ class, the check says that nobody changed the class without a change of the file.
// When a Rust class replaces the C++ class (a slice defines ARAEPLAY_RUST_<TYPE>), the same check says that the Rust class gives QML the same contract.
//
// ARAEPLAY_WRITE_CONTRACT=1 writes the files from the types. ARAEPLAY_CONTRACT_DUMP_DIR=<folder> writes the dump of every type to that folder
// (the file name is the same). src/tools/qmlcontract-diff.py compares two such folders.
#include "testing/metaobjectdump.h"
#include "ui/qmltypes.h"

#if ARAEPLAY_UI_RUST
#include "araeplay_desktop/src/group_members_model.cxxqt.h"
#include "araeplay_desktop/src/group_queue_model.cxxqt.h"
#include "araeplay_desktop/src/group_suggestions_model.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/song_links.cxxqt.h"
#include "ui/shim/shortcutparts.h"
#else
#include "core/offline/offlinemanager.h"
#include "group/groupmodels.h"
#include "testing/fakediscovery.h"
#include "testing/memorycredentialstore.h"
#include "ui/autotests/fakeshortcutregistry.h"
#include "ui/glue/songlinks.h"
#endif

#include <KLocalizedString>
#include <KSharedConfig>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>

#include <functional>
#include <memory>
#include <type_traits>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
/// One QML type. "registration" is the class that has the QML macros (a foreign struct). "type" is the class that QML uses.
struct Entry {
    QString name; ///< The C++ class of the type, and the name of its file.
    const QMetaObject *registration;
    const QMetaObject *type;
    std::function<QJsonValue()> roles; ///< The roles of the rows. Empty for a type that is not a model.
    const QMetaObject *extension = nullptr; ///< The class of QML_EXTENDED (the shim for the enum names of a Rust object), or null.
};

/// The extension class of a registration (QML_EXTENDED), or null when the registration has none.
template<typename Foreign>
const QMetaObject *extensionOf()
{
    using Extension = typename QQmlPrivate::QmlExtended<Foreign>::Type;
    if constexpr (std::is_void_v<Extension>) {
        return nullptr;
    } else {
        return &Extension::staticMetaObject;
    }
}

#define ENTRY(NAME, FOREIGN) \
    {QStringLiteral(#NAME), &FOREIGN::staticMetaObject, &QQmlPrivate::QmlResolved<FOREIGN>::Type::staticMetaObject, nullptr, extensionOf<FOREIGN>()}

// The registration struct of a type. A Rust class replaces the struct in `rust` mode (see qmltypes.h).
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
using SessionRegistration = BackendForeign;
#else
using SessionRegistration = SessionForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYQUEUEMODEL)
using PlayQueueModelRegistration = PlayQueueModelRustForeign;
#else
using PlayQueueModelRegistration = PlayQueueModelForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACK)
using PlaybackRegistration = PlaybackRustForeign;
#else
using PlaybackRegistration = PlaybackForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACKMODES)
using PlaybackModesRegistration = PlaybackModesRustForeign;
#else
using PlaybackModesRegistration = PlaybackModesForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSHORTCUTS)
using AppShortcutsRegistration = AppShortcutsRustForeign;
#else
using AppShortcutsRegistration = AppShortcutsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPNOTIFIER)
using GroupNotifierRegistration = GroupNotifierRustForeign;
#else
using GroupNotifierRegistration = GroupNotifierForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINE)
using OfflineRegistration = OfflineRustForeign;
#else
using OfflineRegistration = OfflineForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINEPINSMODEL)
using OfflinePinsModelRegistration = OfflinePinsModelRustForeign;
#else
using OfflinePinsModelRegistration = OfflinePinsModelForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DISCORD)
using DiscordRegistration = DiscordRustForeign;
#else
using DiscordRegistration = DiscordForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISER)
using VisualiserRegistration = VisualiserRustForeign;
#else
using VisualiserRegistration = VisualiserForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISERITEM)
using VisualiserItemRegistration = VisualiserItemRustForeign;
#else
using VisualiserItemRegistration = VisualiserItemForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ANNOTATIONS)
using AnnotationsRegistration = AnnotationsRustForeign;
#else
using AnnotationsRegistration = AnnotationsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYLISTS)
using PlaylistsRegistration = PlaylistsRustForeign;
#else
using PlaylistsRegistration = PlaylistsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_BOOKMARKS)
using BookmarksRegistration = BookmarksRustForeign;
#else
using BookmarksRegistration = BookmarksForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_RADIO)
using RadioRegistration = RadioRustForeign;
#else
using RadioRegistration = RadioForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LISTENINGSTATS)
using ListeningStatsRegistration = ListeningStatsRustForeign;
#else
using ListeningStatsRegistration = ListeningStatsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SCROBBLER)
using ScrobblerRegistration = ScrobblerRustForeign;
#else
using ScrobblerRegistration = ScrobblerForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SLEEPTIMER)
using SleepTimerRegistration = SleepTimerRustForeign;
#else
using SleepTimerRegistration = SleepTimerForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LYRICS)
using LyricsRegistration = LyricsRustForeign;
#else
using LyricsRegistration = LyricsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_TRAYICON)
using TrayIconRegistration = TrayRustForeign;
#else
using TrayIconRegistration = TrayIconForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
using GlobalShortcutsRegistration = GlobalShortcutsRustForeign;
#else
using GlobalShortcutsRegistration = GlobalShortcutsForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DYNAMICTHEME)
using DynamicThemeRegistration = DynamicThemeRustForeign;
#else
using DynamicThemeRegistration = DynamicThemeForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SEARCH)
using SearchRegistration = SearchRustForeign;
#else
using SearchRegistration = SearchForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPTEXT)
using GroupTextRegistration = GroupTextRustForeign;
#else
using GroupTextRegistration = GroupTextForeign;
#endif

#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSETTINGS)
using AppSettingsRegistration = AppSettingsRustForeign;
#else
using AppSettingsRegistration = AppSettingsForeign;
#endif

/// The types that a Rust class implements in this build. PlayHistoryModel is a Rust class in both modes.
QSet<QString> rustTypes()
{
    QSet<QString> names{QStringLiteral("PlayHistoryModel")};
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SESSION)
    names.insert(QStringLiteral("Session"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSHORTCUTS)
    names.insert(QStringLiteral("AppShortcuts"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LIBRARYMODEL)
    names.insert(QStringLiteral("LibraryModel"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_HOMEALBUMLIST)
    names.insert(QStringLiteral("HomeAlbumList"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ARTISTINFOSOURCE)
    names.insert(QStringLiteral("ArtistInfoSource"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LIBRARYSERVICE)
    names.insert(QStringLiteral("LibraryService"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACK)
    names.insert(QStringLiteral("Playback"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACKCONTROLLER)
    names.insert(QStringLiteral("PlaybackController"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_EQUALIZER)
    names.insert(QStringLiteral("Equalizer"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_REPLAYGAIN)
    names.insert(QStringLiteral("ReplayGain"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYQUEUEMODEL)
    names.insert(QStringLiteral("PlayQueueModel"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_QUEUESCHEDULE)
    names.insert(QStringLiteral("QueueSchedule"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_QUEUESHARING)
    names.insert(QStringLiteral("QueueSharing"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYBACKMODES)
    names.insert(QStringLiteral("PlaybackModes"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_ANNOTATIONS)
    names.insert(QStringLiteral("Annotations"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINE)
    names.insert(QStringLiteral("OfflineController"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINEPINSMODEL)
    names.insert(QStringLiteral("OfflinePinsModel"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_OFFLINEMODE)
    names.insert(QStringLiteral("OfflineMode"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_WRITEQUEUE)
    names.insert(QStringLiteral("WriteQueue"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_PLAYLISTS)
    names.insert(QStringLiteral("Playlists"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_BOOKMARKS)
    names.insert(QStringLiteral("Bookmarks"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_RADIO)
    names.insert(QStringLiteral("RadioStations"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LISTENINGSTATS)
    names.insert(QStringLiteral("ListeningStats"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SCROBBLER)
    names.insert(QStringLiteral("Scrobbler"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SLEEPTIMER)
    names.insert(QStringLiteral("SleepTimer"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_LYRICS)
    names.insert(QStringLiteral("LyricsController"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_TRAYICON)
    names.insert(QStringLiteral("TrayIcon"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GLOBALSHORTCUTS)
    names.insert(QStringLiteral("GlobalShortcuts"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSHORTCUTS)
    names.insert(QStringLiteral("AppShortcuts"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SEARCH)
    names.insert(QStringLiteral("Search"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DISCORD)
    names.insert(QStringLiteral("DiscordController"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISER)
    names.insert(QStringLiteral("VisualiserController"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_VISUALISERITEM)
    names.insert(QStringLiteral("VisualiserItem"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_DYNAMICTHEME)
    names.insert(QStringLiteral("DynamicTheme"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_APPSETTINGS)
    names.insert(QStringLiteral("AppSettings"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_STREAMFORMAT)
    names.insert(QStringLiteral("StreamFormat"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_SORTOPTIONS)
    names.insert(QStringLiteral("SortOptions"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPPLAYBACK)
    names.insert(QStringLiteral("GroupPlayback"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPBROWSER)
    names.insert(QStringLiteral("GroupBrowser"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPNOTIFIER)
    names.insert(QStringLiteral("GroupNotifier"));
#endif
#if ARAEPLAY_UI_RUST && defined(ARAEPLAY_RUST_GROUPTEXT)
    names.insert(QStringLiteral("GroupText"));
#endif
    return names;
}
} // namespace

class TestQmlContract : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
#if ARAEPLAY_UI_RUST
    Rust::AppShortcuts *m_appShortcuts = nullptr;
    std::unique_ptr<Rust::OfflineController> m_offlineController;
    std::unique_ptr<Rust::Bookmarks> m_bookmarks;
    std::unique_ptr<Rust::RadioStations> m_radio;
    std::unique_ptr<Rust::GlobalShortcuts> m_shortcuts;
    std::unique_ptr<Rust::GroupBrowser> m_browser;
#else
    MemoryCredentialStore m_credentials;
    FakeBrowserBackend m_browserBackend;
    std::unique_ptr<Session> m_session;
    std::unique_ptr<Playback> m_playback;
    std::unique_ptr<OfflineManager> m_offline;
    std::unique_ptr<AppSettings> m_settings;
    std::unique_ptr<AppShortcuts> m_appShortcuts;
    std::unique_ptr<OfflineController> m_offlineController;
    std::unique_ptr<Bookmarks> m_bookmarks;
    std::unique_ptr<RadioStations> m_radio;
    std::unique_ptr<GlobalShortcuts> m_shortcuts;
    std::unique_ptr<GroupBrowser> m_browser;
#endif
    QList<Entry> m_entries;

    static QString contractDir()
    {
        return QStringLiteral(ARAEPLAY_CONTRACT_DIR);
    }

    static QJsonValue rolesOfModel(const QAbstractItemModel &model)
    {
        return dumpRoles(model);
    }

    QList<Entry> makeEntries()
    {
        QList<Entry> entries{
        ENTRY(Session, SessionRegistration),
        ENTRY(LibraryModel, LibraryModelForeign),
        ENTRY(HomeAlbumList, HomeAlbumListForeign),
        ENTRY(ArtistInfoSource, ArtistInfoSourceForeign),
        ENTRY(PlayHistoryModel, PlayHistoryModelForeign),
        ENTRY(LibraryService, LibraryServiceForeign),
        ENTRY(Playback, PlaybackRegistration),
        ENTRY(PlaybackController, PlaybackControllerForeign),
        ENTRY(Equalizer, EqualizerForeign),
        ENTRY(ReplayGain, ReplayGainForeign),
        ENTRY(PlayQueueModel, PlayQueueModelRegistration),
        ENTRY(QueueSchedule, QueueScheduleForeign),
        ENTRY(QueueSharing, QueueSharingForeign),
        ENTRY(PlaybackModes, PlaybackModesRegistration),
        ENTRY(Annotations, AnnotationsRegistration),
        ENTRY(OfflineController, OfflineRegistration),
        ENTRY(OfflinePinsModel, OfflinePinsModelRegistration),
        ENTRY(OfflineMode, OfflineModeForeign),
        ENTRY(WriteQueue, WriteQueueForeign),
        ENTRY(Playlists, PlaylistsRegistration),
        ENTRY(Bookmarks, BookmarksRegistration),
        ENTRY(RadioStations, RadioRegistration),
        ENTRY(ListeningStats, ListeningStatsRegistration),
        ENTRY(Scrobbler, ScrobblerRegistration),
        ENTRY(SleepTimer, SleepTimerRegistration),
        ENTRY(LyricsController, LyricsRegistration),
        ENTRY(TrayIcon, TrayIconRegistration),
        ENTRY(GlobalShortcuts, GlobalShortcutsRegistration),
        ENTRY(AppShortcuts, AppShortcutsRegistration),
        ENTRY(Search, SearchRegistration),
        ENTRY(DiscordController, DiscordRegistration),
        ENTRY(VisualiserController, VisualiserRegistration),
        ENTRY(VisualiserItem, VisualiserItemRegistration),
        ENTRY(DynamicTheme, DynamicThemeRegistration),
        ENTRY(AppSettings, AppSettingsRegistration),
        ENTRY(StreamFormat, StreamFormatForeign),
        ENTRY(SortSpec, SortSpecForeign),
        ENTRY(SortOptions, SortOptionsForeign),
        ENTRY(GroupPlayback, GroupPlaybackForeign),
        ENTRY(GroupBrowser, GroupBrowserForeign),
        ENTRY(GroupNotifier, GroupNotifierRegistration),
        ENTRY(GroupText, GroupTextRegistration),
        // The value type of the group mode: the class itself holds the registration.
        {QStringLiteral("GroupModeValues"), &GroupModeValues::staticMetaObject, &GroupModeValues::staticMetaObject, nullptr},
#if ARAEPLAY_UI_RUST
        // Types that QML reaches through a property of another type. They have no registration of their own.
        {QStringLiteral("SongLinks"), nullptr, &Rust::SongLinks::staticMetaObject, nullptr},
        {QStringLiteral("LyricsModel"), nullptr, &Rust::LyricsModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupMembersModel"), nullptr, &Rust::GroupMembersModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupQueueModel"), nullptr, &Rust::GroupQueueModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupSuggestionsModel"), nullptr, &Rust::GroupSuggestionsModel::staticMetaObject, nullptr},
        };
        // Only a model needs an object: the roles of the rows come from the object. The other members come from the class.
        const QHash<QString, std::function<QJsonValue()>> roles{
            {QStringLiteral("LibraryModel"),
             [] {
                 // The roles of the rows are the properties of the record of the entity.
                 QJsonObject byEntity;
                 for (const char *entity : {"album", "artist", "song", "genre", "playlist"}) {
                     Rust::LibraryModel model;
                     model.setEntity(QString::fromLatin1(entity));
                     byEntity.insert(QString::fromLatin1(entity), dumpRoles(model));
                 }
                 return QJsonValue(byEntity);
             }},
            {QStringLiteral("HomeAlbumList"), [] { return rolesOfModel(Rust::HomeAlbumList()); }},
            {QStringLiteral("PlayHistoryModel"), [] { return rolesOfModel(Rust::PlayHistoryCoreModel()); }},
            {QStringLiteral("PlayQueueModel"), [] { return rolesOfModel(Rust::PlayQueueModel()); }},
            {QStringLiteral("OfflinePinsModel"), [this] { return rolesOfModel(*m_offlineController->getPins()); }},
            {QStringLiteral("Bookmarks"), [this] { return rolesOfModel(*m_bookmarks); }},
            {QStringLiteral("RadioStations"), [this] { return rolesOfModel(*m_radio); }},
            {QStringLiteral("GlobalShortcuts"), [this] { return rolesOfModel(*m_shortcuts); }},
            {QStringLiteral("AppShortcuts"), [this] { return rolesOfModel(*m_appShortcuts); }},
            {QStringLiteral("GroupBrowser"), [this] { return rolesOfModel(*m_browser); }},
            {QStringLiteral("LyricsModel"), [] { return rolesOfModel(Rust::LyricsModel()); }},
            {QStringLiteral("GroupMembersModel"), [] { return rolesOfModel(Rust::GroupMembersModel()); }},
            {QStringLiteral("GroupQueueModel"), [] { return rolesOfModel(Rust::GroupQueueModel()); }},
            {QStringLiteral("GroupSuggestionsModel"), [] { return rolesOfModel(Rust::GroupSuggestionsModel()); }},
        };
#else
        // Types that QML reaches through a property of another type. They have no registration of their own.
        {QStringLiteral("SongLinks"), nullptr, &SongLinks::staticMetaObject, nullptr},
        {QStringLiteral("LyricsModel"), nullptr, &LyricsModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupMembersModel"), nullptr, &GroupMembersModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupQueueModel"), nullptr, &GroupQueueModel::staticMetaObject, nullptr},
        {QStringLiteral("GroupSuggestionsModel"), nullptr, &GroupSuggestionsModel::staticMetaObject, nullptr},
        };
        // Only a model needs an object: the roles of the rows come from the object. The other members come from the class.
        const QHash<QString, std::function<QJsonValue()>> roles{
            {QStringLiteral("LibraryModel"),
             [] {
                 // The roles of the rows are the properties of the record of the entity.
                 QJsonObject byEntity;
                 for (const char *entity : {"album", "artist", "song", "genre", "playlist"}) {
                     LibraryModel model;
                     model.setEntity(QString::fromLatin1(entity));
                     byEntity.insert(QString::fromLatin1(entity), dumpRoles(model));
                 }
                 return QJsonValue(byEntity);
             }},
            {QStringLiteral("HomeAlbumList"), [] { return rolesOfModel(HomeAlbumList()); }},
            {QStringLiteral("PlayHistoryModel"), [] { return rolesOfModel(PlayHistoryModel()); }},
            {QStringLiteral("PlayQueueModel"), [] { return rolesOfModel(PlayQueueModel()); }},
            {QStringLiteral("OfflinePinsModel"), [this] { return rolesOfModel(*m_offlineController->pins()); }},
            {QStringLiteral("Bookmarks"), [this] { return rolesOfModel(*m_bookmarks); }},
            {QStringLiteral("RadioStations"), [this] { return rolesOfModel(*m_radio); }},
            {QStringLiteral("GlobalShortcuts"), [this] { return rolesOfModel(*m_shortcuts); }},
            {QStringLiteral("AppShortcuts"), [this] { return rolesOfModel(*m_appShortcuts); }},
            {QStringLiteral("GroupBrowser"), [this] { return rolesOfModel(*m_browser); }},
            {QStringLiteral("LyricsModel"), [] { return rolesOfModel(LyricsModel()); }},
            {QStringLiteral("GroupMembersModel"), [] { return rolesOfModel(GroupMembersModel()); }},
            {QStringLiteral("GroupQueueModel"), [] { return rolesOfModel(GroupQueueModel()); }},
            {QStringLiteral("GroupSuggestionsModel"), [] { return rolesOfModel(GroupSuggestionsModel()); }},
        };
#endif
        for (Entry &entry : entries) {
            entry.roles = roles.value(entry.name);
        }
        return entries;
    }

    /// What QML sees of the type, as a JSON object.
    static QJsonObject contractOf(const Entry &entry)
    {
        QJsonObject contract = dumpContract(*entry.type, entry.extension);
        contract.insert(QStringLiteral("qml"), entry.registration ? dumpRegistration(*entry.registration) : QJsonObject());
        if (entry.roles) {
            // The roles of a model are in "roles". A model with other roles for each state (LibraryModel) has "rolesBy" with the roles of each state.
            const QJsonValue roles = entry.roles();
            const bool byState = entry.name == QLatin1String("LibraryModel");
            contract.insert(byState ? QStringLiteral("rolesBy") : QStringLiteral("roles"), roles);
        }
        return contract;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        // The objects are made like UiFixture makes them. No object starts a session, a player, or a connection.
        const QString config = m_config.filePath(QStringLiteral("araeplayrc"));
#if ARAEPLAY_UI_RUST
        m_appShortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(config, KConfig::SimpleConfig), this);
        m_offlineController = std::make_unique<Rust::OfflineController>();
        m_bookmarks = std::make_unique<Rust::Bookmarks>();
        m_radio = std::make_unique<Rust::RadioStations>();
        m_shortcuts = std::make_unique<Rust::GlobalShortcuts>();
        m_browser = std::make_unique<Rust::GroupBrowser>();
#else
        m_session = std::make_unique<Session>(m_data.path(), m_cache.path(), &m_credentials);
        m_playback = std::make_unique<Playback>(m_session.get());
        m_offline = std::make_unique<OfflineManager>(m_session->transport());
        m_settings = std::make_unique<AppSettings>(KSharedConfig::openConfig(config, KConfig::SimpleConfig));
        m_appShortcuts = std::make_unique<AppShortcuts>(KSharedConfig::openConfig(config, KConfig::SimpleConfig));
        m_offlineController = std::make_unique<OfflineController>(m_session.get(), m_offline.get(), m_settings.get());
        m_bookmarks = std::make_unique<Bookmarks>(m_session.get(), m_playback.get());
        m_radio = std::make_unique<RadioStations>(m_session.get(), m_playback.get());
        m_shortcuts = std::make_unique<GlobalShortcuts>(std::make_unique<FakeShortcutRegistry>(true), m_playback->controller());
        m_browser = std::make_unique<GroupBrowser>(&m_browserBackend);
#endif
        m_entries = makeEntries();
    }

    void cleanupTestCase()
    {
        m_browser.reset();
        m_shortcuts.reset();
        m_radio.reset();
        m_bookmarks.reset();
        m_offlineController.reset();
#if !ARAEPLAY_UI_RUST
        m_appShortcuts.reset();
        m_settings.reset();
        m_offline.reset();
        m_playback.reset();
        m_session.reset();
#endif
    }

    /// The omit and add file of a type. An empty object when the type has no file.
    static QJsonObject readRustDelta(const QString &name)
    {
        QFile file(contractDir() + QLatin1Char('/') + name + QLatin1String(".rust-omit.json"));
        if (!file.open(QIODevice::ReadOnly)) {
            return {};
        }
        return QJsonDocument::fromJson(file.readAll()).object();
    }

    void theContractOfATypeStaysTheSame_data()
    {
        QTest::addColumn<int>("index");
        const QSet<QString> rust = rustTypes();
        for (int i = 0; i < m_entries.size(); ++i) {
            QTest::newRow(qPrintable(m_entries.at(i).name + (rust.contains(m_entries.at(i).name) ? QStringLiteral(" (Rust)") : QStringLiteral(" (C++)")))) << i;
        }
    }

    /// The type that qmltypes.h registers has the contract of its file. For a C++ type, a difference means that the class changed, and the file must change with it.
    /// For a Rust type, a difference means that the port is not a drop-in replacement.
    void theContractOfATypeStaysTheSame()
    {
        QFETCH(int, index);
        const Entry &entry = m_entries.at(index);
        const QJsonObject actual = contractOf(entry);
        const QByteArray actualText = QJsonDocument(actual).toJson();

        const QString dumpDir = qEnvironmentVariable("ARAEPLAY_CONTRACT_DUMP_DIR");
        if (!dumpDir.isEmpty()) {
            QVERIFY(QDir().mkpath(dumpDir));
            QFile dump(dumpDir + QLatin1Char('/') + entry.name + QLatin1String(".json"));
            QVERIFY2(dump.open(QIODevice::WriteOnly | QIODevice::Truncate), qPrintable(dump.fileName()));
            dump.write(actualText);
        }

        QFile file(contractDir() + QLatin1Char('/') + entry.name + QLatin1String(".json"));
        if (qEnvironmentVariableIsSet("ARAEPLAY_WRITE_CONTRACT")) {
            QVERIFY2(file.open(QIODevice::WriteOnly | QIODevice::Truncate), qPrintable(file.fileName()));
            file.write(actualText);
            return;
        }
        QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(file.fileName() + QStringLiteral(": the file of the type is missing. Write it with ARAEPLAY_WRITE_CONTRACT=1.")));
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        QJsonObject expected = golden;
        QJsonObject compared = actual;
        // A Rust object may differ from its C++ contract only by the members of its omit and add file (see checkRustDelta).
        if (rustTypes().contains(entry.name)) {
            const QJsonObject delta = readRustDelta(entry.name);
            QJsonObject cppPart;
            QJsonObject rustPart;
            const QString problem = Testing::checkRustDelta(golden, actual, delta, &cppPart, &rustPart);
            QVERIFY2(problem.isEmpty(), qPrintable(entry.name + QStringLiteral(".rust-omit.json: ") + problem));
            expected = cppPart;
            compared = rustPart;
        }
        // A list of lines shows the first line that differs. A long text does not.
        QCOMPARE(QString::fromUtf8(QJsonDocument(compared).toJson()).split(QLatin1Char('\n')),
                 QString::fromUtf8(QJsonDocument(expected).toJson()).split(QLatin1Char('\n')));
    }

    /// Every omit and add file has valid entries: a known kind, a name, and a reason. A file of a type that no Rust object has yet is
    /// checked here; a file of a Rust object is checked against the object in theContractOfATypeStaysTheSame.
    void everyRustOmitFileHasReasons()
    {
        const QStringList files = QDir(contractDir()).entryList({QStringLiteral("*.rust-omit.json")});
        for (const QString &file : files) {
            QFile input(contractDir() + QLatin1Char('/') + file);
            QVERIFY2(input.open(QIODevice::ReadOnly), qPrintable(file));
            const QJsonObject delta = QJsonDocument::fromJson(input.readAll()).object();
            for (const QString list : {QStringLiteral("omit"), QStringLiteral("add")}) {
                for (const QJsonValue &value : delta.value(list).toArray()) {
                    const QJsonObject entry = value.toObject();
                    const QString where = file + QLatin1String(": ") + list;
                    QVERIFY2(!Testing::contractListOf(entry.value(QStringLiteral("kind")).toString()).isEmpty(), qPrintable(where + QLatin1String(": unknown kind")));
                    QVERIFY2(!entry.value(QStringLiteral("name")).toString().isEmpty(), qPrintable(where + QLatin1String(": no name")));
                    QVERIFY2(!entry.value(QStringLiteral("reason")).toString().trimmed().isEmpty(), qPrintable(where + QLatin1String(": no reason")));
                }
            }
        }
    }

    /// A file of a type that no longer exists is an error. Delete the file with the type.
    void everyFileHasAType()
    {
        QSet<QString> names;
        for (const Entry &entry : std::as_const(m_entries)) {
            names.insert(entry.name + QLatin1String(".json"));
        }
        const QStringList files = QDir(contractDir()).entryList({QStringLiteral("*.json")});
        QVERIFY(!files.isEmpty());
        for (const QString &file : files) {
            // The omit files (<Type>.rust-omit.json) belong to a type too: they name the members that a Rust object leaves out.
            const QString type = file.endsWith(QLatin1String(".rust-omit.json")) ? file.chopped(QStringLiteral(".rust-omit.json").size()) + QLatin1String(".json") : file;
            QVERIFY2(names.contains(type), qPrintable(file + QStringLiteral(" has no type in this test")));
        }
    }
};

QTEST_MAIN(TestQmlContract)
#include "tst_qmlcontract.moc"
