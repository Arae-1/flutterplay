// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/dynamictheme.h"

#include "core/api/apierror.h"
#include "core/library/coverartcache.h"
#include "core/library/song.h"
#include "core/player/playbackcontroller.h"
#include "core/theme/kdecolorscheme.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/session.h"

#include <QApplication>
#include <QCryptographicHash>
#include <QFile>
#include <QGuiApplication>
#include <QImageReader>
#include <QPalette>
#include <QRunnable>
#include <QStyleHints>
#include <QThreadPool>

namespace Araeplay
{
namespace
{
/// The size that the object asks the cover cache for when no file of the cover exists yet.
constexpr int kRequestSize = 128;
/// The property of the application that names the colour scheme file. The platform theme of Kirigami and KColorSchemeManager use it.
constexpr const char *kSchemePathProperty = "KDE_COLOR_SCHEME_PATH";

/// Reads an image and calculates its palette on a thread of the global pool. The job is an object of the main thread. It ends with
/// deleteLater() in that thread, after the signal went out.
class PaletteJob : public QObject, public QRunnable
{
    Q_OBJECT

public:
    PaletteJob(QString file, QByteArray data)
        : m_file(std::move(file))
        , m_data(std::move(data))
    {
        setAutoDelete(false);
    }

    void run() override
    {
        const QImage image = m_file.isEmpty() ? QImage::fromData(m_data) : QImageReader(m_file).read();
        Q_EMIT calculated(DynamicColors::fromImage(image));
        deleteLater();
    }

Q_SIGNALS:
    void calculated(const std::optional<Araeplay::DynamicColors::Palette> &palette);

private:
    QString m_file;
    QByteArray m_data;
};
} // namespace

DynamicTheme::DynamicTheme(Session *session, PlaybackController *controller, AppSettings *settings, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_controller(controller)
    , m_settings(settings)
{
    m_dark = systemIsDark();
    Q_ASSERT(m_files.isValid());
    connect(m_settings, &AppSettings::dynamicThemeChanged, this, &DynamicTheme::refresh);
    connect(m_controller, &PlaybackController::currentSongInfoChanged, this, &DynamicTheme::refresh);
    connect(m_controller, &PlaybackController::currentSongChanged, this, &DynamicTheme::refresh);
    // Another server has other cover ids, and the cover cache of a new server is a new object.
    connect(m_session, &Session::libraryChanged, this, [this]() {
        m_cache.clear();
        m_key.clear();
        refresh();
    });
    if (QGuiApplication::styleHints()) {
        connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this, [this]() {
            setSchemeOverride(m_schemeOverride);
        });
    }
    refresh();
}

DynamicTheme::~DynamicTheme()
{
    // The application keeps its colours after the object: give the system colours back, before the folder of the files goes away.
    m_palette.reset();
    applyToApplication();
}

const QList<int> &DynamicTheme::lookupSizes()
{
    static const QList<int> sizes{128, 64, 256, 512, 1024};
    return sizes;
}

bool DynamicTheme::systemIsDark() const
{
    if (m_schemeOverride) {
        return *m_schemeOverride;
    }
    if (!qGuiApp) {
        return false;
    }
    const Qt::ColorScheme system = QGuiApplication::styleHints()->colorScheme();
    if (system != Qt::ColorScheme::Unknown) {
        return system == Qt::ColorScheme::Dark;
    }
    return QGuiApplication::palette().color(QPalette::Window).lightness() < 128;
}

void DynamicTheme::setSchemeOverride(std::optional<bool> dark)
{
    m_schemeOverride = dark;
    const bool now = systemIsDark();
    if (now != m_dark) {
        m_dark = now;
        if (m_palette) {
            applyToApplication();
            Q_EMIT changed();
        }
    }
}

const DynamicColors::Scheme *DynamicTheme::scheme() const
{
    if (!m_palette) {
        return nullptr;
    }
    return m_dark ? &m_palette->dark : &m_palette->light;
}

void DynamicTheme::refresh()
{
    QString key;
    if (m_settings->dynamicTheme() && m_controller->hasSong()) {
        key = qvariant_cast<Song>(m_controller->currentSongVariant()).coverArtKey();
    }
    if (key.isEmpty()) {
        m_key.clear();
        ++m_request;
        setPalette(std::nullopt);
        return;
    }
    if (key == m_key) {
        // The same cover (the same album): the palette stays, and nothing starts again.
        return;
    }
    m_key = key;
    const quint64 request = ++m_request;
    if (const Entry *known = m_cache.object(key)) {
        setPalette(known->palette);
        return;
    }
    startCalculation(key, request);
}

void DynamicTheme::startCalculation(const QString &key, quint64 request)
{
    CoverArtCache *cache = m_session->coverArtCache();
    if (!cache) {
        m_key.clear();
        setPalette(std::nullopt);
        return;
    }
    // A file that the app has already (the offline cover, or a cover that the bar or a page loaded) costs no request.
    for (int size : lookupSizes()) {
        const QString file = cache->existingFile(key, size);
        if (!file.isEmpty()) {
            calculate(key, request, file, QByteArray());
            return;
        }
    }
    cache->request(key, kRequestSize, this, [this, key, request](ApiResult<QByteArray> result) {
        if (request != m_request) {
            return;
        }
        if (!result.ok()) {
            // The cover is not there (the server is not reachable, or the app is offline). A later song tries again.
            m_key.clear();
            setPalette(std::nullopt);
            return;
        }
        calculate(key, request, QString(), result.value());
    });
}

void DynamicTheme::calculate(const QString &key, quint64 request, const QString &file, const QByteArray &data)
{
    ++m_calculations;
    auto *job = new PaletteJob(file, data);
    connect(
        job,
        &PaletteJob::calculated,
        this,
        [this, key, request](const std::optional<DynamicColors::Palette> &palette) {
            finished(key, request, palette);
        },
        Qt::QueuedConnection);
    QThreadPool::globalInstance()->start(job);
}

void DynamicTheme::finished(const QString &key, quint64 request, const std::optional<DynamicColors::Palette> &palette)
{
    // The result is kept for the cover, also when the user has gone to another song.
    m_cache.insert(key, new Entry{palette});
    if (request == m_request) {
        setPalette(palette);
    }
}

void DynamicTheme::setPalette(const std::optional<DynamicColors::Palette> &palette)
{
    if (m_palette == palette) {
        return;
    }
    m_palette = palette;
    applyToApplication();
    Q_EMIT changed();
}

void DynamicTheme::applyToApplication()
{
    const DynamicColors::Scheme *current = scheme();
    if (!current) {
        if (m_applied) {
            qApp->setProperty(kSchemePathProperty, m_systemSchemePath);
            QApplication::setPalette(m_systemPalette);
            m_applied = false;
        }
        return;
    }
    if (!m_applied) {
        m_systemSchemePath = qApp->property(kSchemePathProperty);
        m_systemPalette = QApplication::palette();
        m_applied = true;
    }
    // The platform theme keeps the files that it read, by their path. A scheme gets a file with its own name, so a changed scheme is read again.
    const QByteArray content = KdeColorScheme::fileContent(*current, QStringLiteral("araeplay"));
    const QString path = m_files.filePath(QString::fromLatin1(QCryptographicHash::hash(content, QCryptographicHash::Sha1).toHex()) + QStringLiteral(".colors"));
    if (!QFile::exists(path)) {
        QFile file(path);
        if (!file.open(QIODevice::WriteOnly) || file.write(content) != content.size()) {
            qWarning("The colour scheme file cannot be written.");
            return;
        }
    }
    qApp->setProperty(kSchemePathProperty, path);
    QApplication::setPalette(KdeColorScheme::palette(*current));
}
} // namespace Araeplay

#include "dynamictheme.moc"
