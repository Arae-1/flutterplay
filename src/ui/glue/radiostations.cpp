// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/radiostations.h"

#include "core/api/subsonicclient.h"
#include "core/player/playbackcontroller.h"
#include "group/groupplayback.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QMetaProperty>
#include <QUrl>

namespace Araeplay
{
namespace
{
QString normalizedHttpUrl(const QString &text)
{
    const QUrl url(text.trimmed());
    const QString scheme = url.scheme().toLower();
    if (!url.isValid() || url.host().isEmpty() || (scheme != QLatin1String("http") && scheme != QLatin1String("https"))) {
        return {};
    }
    return url.toString(QUrl::FullyEncoded);
}

struct ValidatedStationInput {
    QString name;
    QString streamUrl;
    QString homePageUrl;
    QString errorMessage;
    bool valid = false;
};

ValidatedStationInput validateStationInput(const QString &name, const QString &streamUrl, const QString &homePageUrl)
{
    ValidatedStationInput result;
    result.name = name.trimmed();
    result.streamUrl = normalizedHttpUrl(streamUrl);
    if (result.name.isEmpty() || result.streamUrl.isEmpty()) {
        result.errorMessage = i18nc("@info:status", "Enter a station name and a valid stream address.");
        return result;
    }
    const QString trimmedHomePage = homePageUrl.trimmed();
    if (!trimmedHomePage.isEmpty()) {
        result.homePageUrl = normalizedHttpUrl(trimmedHomePage);
        if (result.homePageUrl.isEmpty()) {
            result.errorMessage = i18nc("@info:status", "The homepage address is not valid.");
            return result;
        }
    }
    result.valid = true;
    return result;
}
} // namespace

RadioStations::RadioStations(Session *session, Playback *playback, QObject *parent)
    : QAbstractListModel(parent)
    , m_session(session)
    , m_playback(playback)
{
    connect(m_session, &Session::stateChanged, this, &RadioStations::handleSessionChange);
    connect(m_session, &Session::libraryChanged, this, &RadioStations::handleSessionChange);
    connect(m_session, &Session::syncFinished, this, [this]() {
        if (m_session->state() == Session::Ready && !m_session->offlineMode()->isOffline()) {
            refresh();
        }
    });
    connect(m_session->offlineMode(), &OfflineMode::stateChanged, this, [this]() {
        if (!m_session->offlineMode()->isOffline() && m_session->state() == Session::Ready && !m_loaded && !m_loading) {
            refresh();
        }
    });
    handleSessionChange();
}

RadioStations::~RadioStations() = default;

bool RadioStations::isValidStreamUrl(const QString &url)
{
    return !normalizedHttpUrl(url).isEmpty();
}

void RadioStations::handleSessionChange()
{
    SubsonicClient *client = m_session->state() == Session::Ready ? m_session->subsonic() : nullptr;
    if (!client) {
        clear();
        return;
    }
    if (client != m_client) {
        clear();
        m_client = client;
        if (!m_session->offlineMode()->isOffline()) {
            refresh();
        }
    }
}

void RadioStations::clear()
{
    ++m_generation;
    m_client = nullptr;
    setLoading(false);
    setLoaded(false);
    setError({});
    setStations({});
}

void RadioStations::setStations(const QList<InternetRadioStation> &stations)
{
    const int before = count();
    beginResetModel();
    m_stations = stations;
    endResetModel();
    if (before != count()) {
        Q_EMIT countChanged();
    }
}

void RadioStations::setLoading(bool loading)
{
    if (m_loading != loading) {
        m_loading = loading;
        Q_EMIT loadingChanged();
    }
}

void RadioStations::setLoaded(bool loaded)
{
    if (m_loaded != loaded) {
        m_loaded = loaded;
        Q_EMIT loadedChanged();
    }
}

void RadioStations::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void RadioStations::refresh()
{
    SubsonicClient *client = m_session->subsonic();
    if (!client || m_session->state() != Session::Ready || m_session->offlineMode()->isOffline()) {
        return;
    }
    const quint64 generation = ++m_generation;
    setLoading(true);
    setError({});
    client->getInternetRadioStations(this, [this, client, generation](ApiResult<QList<InternetRadioStation>> result) {
        if (generation != m_generation || client != m_session->subsonic()) {
            return;
        }
        setLoading(false);
        if (!result.ok()) {
            const QString text = m_session->describe(result.error());
            setError(text);
            Q_EMIT errorOccurred(text);
            return;
        }
        setStations(result.value());
        setLoaded(true);
    });
}

void RadioStations::createStation(const QString &name, const QString &streamUrl, const QString &homePageUrl)
{
    if (!m_session || m_session->state() != Session::Ready) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    const ValidatedStationInput input = validateStationInput(name, streamUrl, homePageUrl);
    if (!input.valid) {
        Q_EMIT errorOccurred(input.errorMessage);
        return;
    }
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        return;
    }
    client->createInternetRadioStation(input.name, input.streamUrl, input.homePageUrl, this, [this, client](ApiResult<Nothing> result) {
        if (client != m_session->subsonic()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        Q_EMIT stationCreated();
        Q_EMIT message(i18nc("@info", "Radio station added."));
        refresh();
    });
}

void RadioStations::updateStation(const QString &id, const QString &name, const QString &streamUrl, const QString &homePageUrl)
{
    if (id.isEmpty() || !m_session || m_session->state() != Session::Ready) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    const ValidatedStationInput input = validateStationInput(name, streamUrl, homePageUrl);
    if (!input.valid) {
        Q_EMIT errorOccurred(input.errorMessage);
        return;
    }
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        return;
    }
    client->updateInternetRadioStation(id, input.name, input.streamUrl, input.homePageUrl, this, [this, client, id](ApiResult<Nothing> result) {
        if (client != m_session->subsonic()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        Q_EMIT stationUpdated(id);
        Q_EMIT message(i18nc("@info", "Radio station updated."));
        refresh();
    });
}

void RadioStations::deleteStation(const QString &id)
{
    if (id.isEmpty() || !m_session || m_session->state() != Session::Ready) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        return;
    }
    client->deleteInternetRadioStation(id, this, [this, client, id](ApiResult<Nothing> result) {
        if (client != m_session->subsonic()) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT errorOccurred(m_session->describe(result.error()));
            return;
        }
        for (int row = static_cast<int>(m_stations.size()) - 1; row >= 0; --row) {
            if (m_stations.at(row).id == id) {
                beginRemoveRows({}, row, row);
                m_stations.removeAt(row);
                endRemoveRows();
                Q_EMIT countChanged();
            }
        }
        Q_EMIT stationDeleted(id);
        Q_EMIT message(i18nc("@info", "Radio station deleted."));
    });
}

void RadioStations::playStation(int row)
{
    if (row < 0 || row >= m_stations.size() || !m_session || !m_playback || !m_playback->controller()) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    if (m_playback->group() && m_playback->group()->inGroup()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "Not available in a group"));
        return;
    }
    const InternetRadioStation &station = m_stations.at(row);
    const QString validUrl = normalizedHttpUrl(station.streamUrl);
    if (validUrl.isEmpty()) {
        Q_EMIT errorOccurred(i18nc("@info:status", "The stream address is not valid."));
        return;
    }
    Song song;
    song.id = !station.id.isEmpty() ? station.id : validUrl;
    song.title = station.name;
    song.streamUrl = validUrl;
    song.coverArtId = station.coverArtId;
    m_playback->controller()->playSongs({song}, 0);
}

int RadioStations::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : static_cast<int>(m_stations.size());
}

QVariant RadioStations::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid)) {
        return {};
    }
    const QMetaObject &type = InternetRadioStation::staticMetaObject;
    const int propertyIndex = role - Qt::UserRole;
    if (propertyIndex < 0 || propertyIndex >= type.propertyCount()) {
        return {};
    }
    return type.property(propertyIndex).readOnGadget(&m_stations.at(index.row()));
}

QHash<int, QByteArray> RadioStations::roleNames() const
{
    QHash<int, QByteArray> names;
    const QMetaObject &type = InternetRadioStation::staticMetaObject;
    for (int i = 0; i < type.propertyCount(); ++i) {
        names.insert(Qt::UserRole + i, type.property(i).name());
    }
    return names;
}

QVariant RadioStations::item(int row) const
{
    return row >= 0 && row < m_stations.size() ? QVariant::fromValue(m_stations.at(row)) : QVariant();
}
} // namespace Araeplay
