// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QString>
#include <QVariant>

namespace Araeplay
{
class Playback;
class Session;
class SubsonicClient;

/// The internet radio stations on the server.
///
/// The model follows the session: it loads stations when the session enters the Ready state,
/// clears them when the server disconnects, and reloads them on refresh().
/// The session and playback objects must outlive this object.
class RadioStations : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    Q_PROPERTY(bool loaded READ isLoaded NOTIFY loadedChanged)
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)

public:
    RadioStations(Session *session, Playback *playback, QObject *parent = nullptr);
    ~RadioStations() override;

    int count() const
    {
        return static_cast<int>(m_stations.size());
    }
    bool isLoading() const
    {
        return m_loading;
    }
    bool isLoaded() const
    {
        return m_loaded;
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// Return the station of a row as an InternetRadioStation value, or an invalid value for an invalid row.
    Q_INVOKABLE QVariant item(int row) const;
    /// Return true when the address uses the http or https scheme and has a host.
    Q_INVOKABLE static bool isValidStreamUrl(const QString &url);
    /// Reload stations from the server.
    Q_INVOKABLE void refresh();
    /// Create a radio station on the server.
    Q_INVOKABLE void createStation(const QString &name, const QString &streamUrl, const QString &homePageUrl = {});
    /// Update an existing radio station on the server.
    Q_INVOKABLE void updateStation(const QString &id, const QString &name, const QString &streamUrl, const QString &homePageUrl = {});
    /// Delete a radio station from the server.
    Q_INVOKABLE void deleteStation(const QString &id);
    /// Replace the queue with the station of a row and play it.
    Q_INVOKABLE void playStation(int row);

Q_SIGNALS:
    void countChanged();
    void loadingChanged();
    void loadedChanged();
    void errorChanged();
    void stationCreated();
    void stationUpdated(const QString &stationId);
    void stationDeleted(const QString &stationId);
    void message(const QString &text);
    void errorOccurred(const QString &text);

private:
    void handleSessionChange();
    void clear();
    void setStations(const QList<InternetRadioStation> &stations);
    void setLoading(bool loading);
    void setLoaded(bool loaded);
    void setError(const QString &message);

    Session *m_session;
    Playback *m_playback;
    QPointer<SubsonicClient> m_client;
    QList<InternetRadioStation> m_stations;
    bool m_loading = false;
    bool m_loaded = false;
    QString m_errorMessage;
    quint64 m_generation = 0;
};
} // namespace Araeplay
