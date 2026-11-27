// SPDX-License-Identifier: GPL-3.0-or-later
// The contract test of the QML types. It makes no network call.
//
// Each QML type has a file "contracts/<C++ class>.json". The file holds what QML sees of the type: the registration (name, singleton, creatable),
// the properties, the signals, the methods, the enums, and the roles of a model. The test compares the type that qmltypes.h registers with its file,
// checking that the Rust class gives QML the expected contract (and its `.rust-omit.json` delta if present).
//
// FLUTTERPLAY_WRITE_CONTRACT=1 writes the files from the types. FLUTTERPLAY_CONTRACT_DUMP_DIR=<folder> writes the dump of every type to that folder
// (the file name is the same). src/tools/qmlcontract-diff.py compares two such folders.
#include "testing/metaobjectdump.h"
#include "ui/qmltypes.h"

#include "flutterplay_desktop/src/group_members_model.cxxqt.h"
#include "flutterplay_desktop/src/group_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/group_suggestions_model.cxxqt.h"
#include "flutterplay_desktop/src/lyrics.cxxqt.h"
#include "flutterplay_desktop/src/song_links.cxxqt.h"
#include "ui/shim/shortcutparts.h"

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

using namespace Flutterplay;
using namespace Flutterplay::Testing;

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

/// The types that a Rust class implements.
QSet<QString> rustTypes()
{
    return {
        QStringLiteral("PlayHistoryModel"),
        QStringLiteral("Session"),
        QStringLiteral("AppShortcuts"),
        QStringLiteral("LibraryModel"),
        QStringLiteral("HomeAlbumList"),
        QStringLiteral("ArtistInfoSource"),
        QStringLiteral("LibraryService"),
        QStringLiteral("Playback"),
        QStringLiteral("PlaybackController"),
        QStringLiteral("Equalizer"),
        QStringLiteral("ReplayGain"),
        QStringLiteral("PlayQueueModel"),
        QStringLiteral("QueueSchedule"),
        QStringLiteral("QueueSharing"),
        QStringLiteral("PlaybackModes"),
        QStringLiteral("Annotations"),
        QStringLiteral("OfflineController"),
        QStringLiteral("OfflinePinsModel"),
        QStringLiteral("OfflineMode"),
        QStringLiteral("WriteQueue"),
        QStringLiteral("Playlists"),
        QStringLiteral("Bookmarks"),
        QStringLiteral("RadioStations"),
        QStringLiteral("ListeningStats"),
        QStringLiteral("Scrobbler"),
        QStringLiteral("SleepTimer"),
        QStringLiteral("LyricsController"),
        QStringLiteral("TrayIcon"),
        QStringLiteral("GlobalShortcuts"),
        QStringLiteral("Search"),
        QStringLiteral("DiscordController"),
        QStringLiteral("VisualiserController"),
        QStringLiteral("VisualiserItem"),
        QStringLiteral("DynamicTheme"),
        QStringLiteral("AppSettings"),
        QStringLiteral("StreamFormat"),
        QStringLiteral("SortOptions"),
        QStringLiteral("GroupPlayback"),
        QStringLiteral("GroupBrowser"),
        QStringLiteral("GroupNotifier"),
        QStringLiteral("GroupText"),
    };
}
} // namespace

class TestQmlContract : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    Rust::AppShortcuts *m_appShortcuts = nullptr;
    std::unique_ptr<Rust::OfflineController> m_offlineController;
    std::unique_ptr<Rust::Bookmarks> m_bookmarks;
    std::unique_ptr<Rust::RadioStations> m_radio;
    std::unique_ptr<Rust::GlobalShortcuts> m_shortcuts;
    std::unique_ptr<Rust::GroupBrowser> m_browser;
    QList<Entry> m_entries;

    static QString contractDir()
    {
        return QStringLiteral(FLUTTERPLAY_CONTRACT_DIR);
    }

    static QJsonValue rolesOfModel(const QAbstractItemModel &model)
    {
        return dumpRoles(model);
    }

    QList<Entry> makeEntries()
    {
        QList<Entry> entries{
        ENTRY(Session, BackendForeign),
        ENTRY(LibraryModel, LibraryModelForeign),
        ENTRY(HomeAlbumList, HomeAlbumListForeign),
        ENTRY(ArtistInfoSource, ArtistInfoSourceForeign),
        ENTRY(PlayHistoryModel, PlayHistoryModelForeign),
        ENTRY(LibraryService, LibraryServiceForeign),
        ENTRY(Playback, PlaybackRustForeign),
        ENTRY(PlaybackController, PlaybackControllerForeign),
        ENTRY(Equalizer, EqualizerForeign),
        ENTRY(ReplayGain, ReplayGainForeign),
        ENTRY(PlayQueueModel, PlayQueueModelRustForeign),
        ENTRY(QueueSchedule, QueueScheduleForeign),
        ENTRY(QueueSharing, QueueSharingForeign),
        ENTRY(PlaybackModes, PlaybackModesRustForeign),
        ENTRY(Annotations, AnnotationsRustForeign),
        ENTRY(OfflineController, OfflineRustForeign),
        ENTRY(OfflinePinsModel, OfflinePinsModelRustForeign),
        ENTRY(OfflineMode, OfflineModeForeign),
        ENTRY(WriteQueue, WriteQueueForeign),
        ENTRY(Playlists, PlaylistsRustForeign),
        ENTRY(Bookmarks, BookmarksRustForeign),
        ENTRY(RadioStations, RadioRustForeign),
        ENTRY(ListeningStats, ListeningStatsRustForeign),
        ENTRY(Scrobbler, ScrobblerRustForeign),
        ENTRY(SleepTimer, SleepTimerRustForeign),
        ENTRY(LyricsController, LyricsRustForeign),
        ENTRY(TrayIcon, TrayRustForeign),
        ENTRY(GlobalShortcuts, GlobalShortcutsRustForeign),
        ENTRY(AppShortcuts, AppShortcutsRustForeign),
        ENTRY(Search, SearchRustForeign),
        ENTRY(DiscordController, DiscordRustForeign),
        ENTRY(VisualiserController, VisualiserRustForeign),
        ENTRY(VisualiserItem, VisualiserItemRustForeign),
        ENTRY(DynamicTheme, DynamicThemeRustForeign),
        ENTRY(AppSettings, AppSettingsRustForeign),
        ENTRY(StreamFormat, StreamFormatForeign),
        ENTRY(SortSpec, SortSpecForeign),
        ENTRY(SortOptions, SortOptionsForeign),
        ENTRY(GroupPlayback, GroupPlaybackForeign),
        ENTRY(GroupBrowser, GroupBrowserForeign),
        ENTRY(GroupNotifier, GroupNotifierRustForeign),
        ENTRY(GroupText, GroupTextRustForeign),
        // The value type of the group mode: the class itself holds the registration.
        {QStringLiteral("GroupModeValues"), &GroupModeValues::staticMetaObject, &GroupModeValues::staticMetaObject, nullptr},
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
        KLocalizedString::setApplicationDomain("flutterplay");
        // The objects are made like UiFixture makes them. No object starts a session, a player, or a connection.
        const QString config = m_config.filePath(QStringLiteral("flutterplayrc"));
        m_appShortcuts = Shim::makeAppShortcuts(KSharedConfig::openConfig(config, KConfig::SimpleConfig), this);
        m_offlineController = std::make_unique<Rust::OfflineController>();
        m_bookmarks = std::make_unique<Rust::Bookmarks>();
        m_radio = std::make_unique<Rust::RadioStations>();
        m_shortcuts = std::make_unique<Rust::GlobalShortcuts>();
        m_browser = std::make_unique<Rust::GroupBrowser>();
        m_entries = makeEntries();
    }

    void cleanupTestCase()
    {
        m_browser.reset();
        m_shortcuts.reset();
        m_radio.reset();
        m_bookmarks.reset();
        m_offlineController.reset();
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

        const QString dumpDir = qEnvironmentVariable("FLUTTERPLAY_CONTRACT_DUMP_DIR");
        if (!dumpDir.isEmpty()) {
            QVERIFY(QDir().mkpath(dumpDir));
            QFile dump(dumpDir + QLatin1Char('/') + entry.name + QLatin1String(".json"));
            QVERIFY2(dump.open(QIODevice::WriteOnly | QIODevice::Truncate), qPrintable(dump.fileName()));
            dump.write(actualText);
        }

        QFile file(contractDir() + QLatin1Char('/') + entry.name + QLatin1String(".json"));
        if (qEnvironmentVariableIsSet("FLUTTERPLAY_WRITE_CONTRACT")) {
            QVERIFY2(file.open(QIODevice::WriteOnly | QIODevice::Truncate), qPrintable(file.fileName()));
            file.write(actualText);
            return;
        }
        QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(file.fileName() + QStringLiteral(": the file of the type is missing. Write it with FLUTTERPLAY_WRITE_CONTRACT=1.")));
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
