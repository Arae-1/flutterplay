// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/mprisexporter.h"

#include "ui/glue/mpris.h"

#include <QCoreApplication>
#include <QDBusAbstractAdaptor>
#include <QDBusError>
#include <QDBusMessage>
#include <QDBusObjectPath>

namespace Araeplay
{
namespace
{
const auto kPlayerInterface = QStringLiteral("org.mpris.MediaPlayer2.Player");
} // namespace

/// The object at the path of MPRIS. It owns the adaptors, so that more than one Mpris object can have an exporter.
class MprisBusObject : public QObject
{
public:
    MprisBusObject(Mpris *mpris, const QDBusConnection &bus)
        : m_mpris(mpris)
        , m_bus(bus)
    {
    }
    Mpris *mpris() const
    {
        return m_mpris;
    }
    const QDBusConnection &bus() const
    {
        return m_bus;
    }

private:
    Mpris *m_mpris;
    QDBusConnection m_bus;
};

/// org.mpris.MediaPlayer2. The application has one window and one process, so the answers are constant.
class MprisRootAdaptor : public QDBusAbstractAdaptor
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.mpris.MediaPlayer2")
    Q_PROPERTY(bool CanQuit READ canQuit)
    Q_PROPERTY(bool CanRaise READ canRaise)
    Q_PROPERTY(bool HasTrackList READ hasTrackList)
    Q_PROPERTY(QString Identity READ identity)
    Q_PROPERTY(QString DesktopEntry READ desktopEntry)
    Q_PROPERTY(QStringList SupportedUriSchemes READ supportedUriSchemes)
    Q_PROPERTY(QStringList SupportedMimeTypes READ supportedMimeTypes)

public:
    explicit MprisRootAdaptor(MprisBusObject *object)
        : QDBusAbstractAdaptor(object)
        , m_mpris(object->mpris())
    {
    }

    bool canQuit() const
    {
        return true;
    }
    bool canRaise() const
    {
        return true;
    }
    bool hasTrackList() const
    {
        return false;
    }
    QString identity() const
    {
        return QStringLiteral("araeplay");
    }
    /// The name of the desktop file without ".desktop". It is the same as the desktop file name in KAboutData.
    QString desktopEntry() const
    {
        return QStringLiteral("local.arae.araeplay");
    }
    QStringList supportedUriSchemes() const
    {
        return {};
    }
    QStringList supportedMimeTypes() const
    {
        return {};
    }

public Q_SLOTS:
    void Raise()
    {
        Q_EMIT m_mpris->raiseRequested();
    }
    void Quit()
    {
        Q_EMIT m_mpris->quitRequested();
    }

private:
    Mpris *m_mpris;
};

/// org.mpris.MediaPlayer2.Player.
class MprisPlayerAdaptor : public QDBusAbstractAdaptor
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.mpris.MediaPlayer2.Player")
    Q_PROPERTY(QString PlaybackStatus READ playbackStatus)
    Q_PROPERTY(QString LoopStatus READ loopStatus WRITE setLoopStatus)
    Q_PROPERTY(double Rate READ rate WRITE setRate)
    Q_PROPERTY(bool Shuffle READ shuffle WRITE setShuffle)
    Q_PROPERTY(QVariantMap Metadata READ metadata)
    Q_PROPERTY(double Volume READ volume WRITE setVolume)
    Q_PROPERTY(qlonglong Position READ position)
    Q_PROPERTY(double MinimumRate READ minimumRate)
    Q_PROPERTY(double MaximumRate READ maximumRate)
    Q_PROPERTY(bool CanGoNext READ canGoNext)
    Q_PROPERTY(bool CanGoPrevious READ canGoPrevious)
    Q_PROPERTY(bool CanPlay READ canPlay)
    Q_PROPERTY(bool CanPause READ canPause)
    Q_PROPERTY(bool CanSeek READ canSeek)
    Q_PROPERTY(bool CanControl READ canControl)

public:
    explicit MprisPlayerAdaptor(MprisBusObject *object)
        : QDBusAbstractAdaptor(object)
        , m_bus(object->bus())
        , m_mpris(object->mpris())
    {
        connect(m_mpris, &Mpris::seeked, this, &MprisPlayerAdaptor::Seeked);
    }

    QString playbackStatus() const
    {
        return m_mpris->playbackStatus();
    }
    QString loopStatus() const
    {
        return m_mpris->loopStatus();
    }
    void setLoopStatus(const QString &status)
    {
        m_mpris->setLoopStatus(status);
    }
    double rate() const
    {
        return m_mpris->rate();
    }
    void setRate(double rate)
    {
        m_mpris->setRate(rate);
    }
    double minimumRate() const
    {
        return m_mpris->minimumRate();
    }
    double maximumRate() const
    {
        return m_mpris->maximumRate();
    }
    bool shuffle() const
    {
        return m_mpris->shuffle();
    }
    void setShuffle(bool shuffle)
    {
        m_mpris->setShuffle(shuffle);
    }
    QVariantMap metadata() const
    {
        return m_mpris->metadata();
    }
    double volume() const
    {
        return m_mpris->volume();
    }
    void setVolume(double volume)
    {
        m_mpris->setVolume(volume);
    }
    qlonglong position() const
    {
        return m_mpris->position();
    }
    bool canGoNext() const
    {
        return m_mpris->canGoNext();
    }
    bool canGoPrevious() const
    {
        return m_mpris->canGoPrevious();
    }
    bool canPlay() const
    {
        return m_mpris->canPlay();
    }
    bool canPause() const
    {
        return m_mpris->canPause();
    }
    bool canSeek() const
    {
        return m_mpris->canSeek();
    }
    bool canControl() const
    {
        return true;
    }

public Q_SLOTS:
    void Next()
    {
        m_mpris->next();
    }
    void Previous()
    {
        m_mpris->previous();
    }
    void Pause()
    {
        m_mpris->pause();
    }
    void PlayPause()
    {
        m_mpris->playPause();
    }
    void Stop()
    {
        m_mpris->stop();
    }
    void Play()
    {
        m_mpris->play();
    }
    void Seek(qlonglong offset)
    {
        m_mpris->seek(offset);
    }
    void SetPosition(const QDBusObjectPath &trackId, qlonglong position)
    {
        m_mpris->setPosition(trackId.path(), position);
    }
    /// The player opens no URI. The list of the supported URI schemes is empty, so the specification allows an error.
    void OpenUri(const QString &, const QDBusMessage &message)
    {
        message.setDelayedReply(true);
        m_bus.send(message.createErrorReply(QDBusError::NotSupported, QStringLiteral("The player cannot open a URI.")));
    }

Q_SIGNALS:
    void Seeked(qlonglong position);

private:
    QDBusConnection m_bus;
    Mpris *m_mpris;
};

QString MprisExporter::serviceName()
{
    return QStringLiteral("org.mpris.MediaPlayer2.araeplay");
}

QString MprisExporter::instanceName(qint64 pid)
{
    return serviceName() + QStringLiteral(".instance") + QString::number(pid);
}

QString MprisExporter::objectPath()
{
    return QStringLiteral("/org/mpris/MediaPlayer2");
}

MprisExporter::MprisExporter(Mpris *mpris, const QDBusConnection &bus, QObject *parent)
    : QObject(parent)
    , m_mpris(mpris)
    , m_bus(bus)
{
}

MprisExporter::~MprisExporter()
{
    if (!m_registeredName.isEmpty()) {
        m_bus.unregisterObject(objectPath());
        m_bus.unregisterService(m_registeredName);
    }
}

bool MprisExporter::start(QString *error)
{
    Q_ASSERT(m_registeredName.isEmpty());
    const auto fail = [error](const QString &reason) {
        if (error) {
            *error = reason;
        }
        return false;
    };
    if (!m_bus.isConnected()) {
        return fail(m_bus.lastError().message().isEmpty() ? QStringLiteral("The session bus is not connected.") : m_bus.lastError().message());
    }
    m_object = std::make_unique<MprisBusObject>(m_mpris, m_bus);
    new MprisRootAdaptor(m_object.get()); // The object owns the adaptors.
    new MprisPlayerAdaptor(m_object.get());
    if (!m_bus.registerObject(objectPath(), m_object.get(), QDBusConnection::ExportAdaptors)) {
        return fail(QStringLiteral("The object path %1 is in use.").arg(objectPath()));
    }
    // The first instance has the plain name. A later instance has a name with its process id.
    for (const QString &name : {serviceName(), instanceName(QCoreApplication::applicationPid())}) {
        if (m_bus.registerService(name)) {
            m_registeredName = name;
            break;
        }
    }
    if (m_registeredName.isEmpty()) {
        m_bus.unregisterObject(objectPath());
        return fail(QStringLiteral("Another process owns the service names %1 and %2.").arg(serviceName(), instanceName(QCoreApplication::applicationPid())));
    }
    connect(m_mpris, &Mpris::propertiesChanged, this, &MprisExporter::sendPropertiesChanged);
    return true;
}

QString MprisExporter::registeredName() const
{
    return m_registeredName;
}

void MprisExporter::sendPropertiesChanged(const QVariantMap &changed)
{
    QDBusMessage signal = QDBusMessage::createSignal(objectPath(), QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("PropertiesChanged"));
    signal << kPlayerInterface << changed << QStringList();
    m_bus.send(signal);
}
} // namespace Araeplay

#include "mprisexporter.moc"
