// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QDBusConnection>
#include <QObject>
#include <QVariantMap>

#include <memory>

namespace Araeplay
{
class Mpris;
class MprisBusObject;

/// Puts an Mpris object on a D-Bus connection as the media player "org.mpris.MediaPlayer2.araeplay".
///
/// The exporter registers an object with the two adaptors of MPRIS 2 (org.mpris.MediaPlayer2 and org.mpris.MediaPlayer2.Player). They only map
/// names and types to the Mpris object. The exporter also turns the signals of the Mpris object into D-Bus signals.
/// Use one exporter for each Mpris object. The Mpris object must outlive the exporter.
class MprisExporter : public QObject
{
    Q_OBJECT

public:
    static QString serviceName();
    static QString objectPath();

    MprisExporter(Mpris *mpris, const QDBusConnection &bus, QObject *parent = nullptr);
    ~MprisExporter() override;

    /// Register the object and the service name. Return false, with the reason in "error", when the bus is not connected or
    /// another process owns the service name. Call this once.
    bool start(QString *error = nullptr);

private:
    void sendPropertiesChanged(const QVariantMap &changed);

    Mpris *m_mpris;
    QDBusConnection m_bus;
    std::unique_ptr<MprisBusObject> m_object; ///< The registered object. It owns the adaptors.
    bool m_registered = false;
};
} // namespace Araeplay
