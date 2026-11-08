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
/// When another process already owns this name, for example a second instance of the program, the exporter uses the name
/// "org.mpris.MediaPlayer2.araeplay.instance<pid>", as the MPRIS specification says for a second instance.
///
/// The exporter registers an object with the two adaptors of MPRIS 2 (org.mpris.MediaPlayer2 and org.mpris.MediaPlayer2.Player). They only map
/// names and types to the Mpris object. The exporter also turns the signals of the Mpris object into D-Bus signals.
/// Use one exporter for each Mpris object. The Mpris object must outlive the exporter.
class MprisExporter : public QObject
{
    Q_OBJECT

public:
    /// The name of the first instance.
    static QString serviceName();
    /// The name of an instance that finds the first name taken. The number is the process id.
    static QString instanceName(qint64 pid);
    static QString objectPath();

    MprisExporter(Mpris *mpris, const QDBusConnection &bus, QObject *parent = nullptr);
    ~MprisExporter() override;

    /// Register the object and the service name. Return false, with the reason in "error", when the bus is not connected or
    /// another process owns both service names. Call this once.
    bool start(QString *error = nullptr);

    /// The service name that the exporter owns. This is empty before start() and after a failed start().
    QString registeredName() const;

private:
    void sendPropertiesChanged(const QVariantMap &changed);

    Mpris *m_mpris;
    QDBusConnection m_bus;
    std::unique_ptr<MprisBusObject> m_object; ///< The registered object. It owns the adaptors.
    QString m_registeredName;
};
} // namespace Araeplay
