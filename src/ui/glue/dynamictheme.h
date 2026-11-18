// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/theme/dynamiccolors.h"

#include <QCache>
#include <QPalette>
#include <QTemporaryDir>
#include <QVariant>
#include <QObject>
#include <QString>

#include <optional>

namespace Araeplay
{
class AppSettings;
class PlaybackController;
class Session;

/// The colours of the application from the cover of the song that plays.
///
/// The object watches the current song, the option "dynamicTheme" of the settings, and the colour scheme (light or dark) of the system.
/// When the option is on and the song has a cover, the object calculates the colours with DynamicColors on a thread of the global
/// pool and takes the scheme that fits the system. Then it gives the scheme to the whole application as a colour scheme of KDE:
/// it writes a scheme file (KdeColorScheme), sets the property "KDE_COLOR_SCHEME_PATH" of the application, and sets the application
/// palette. This is what the colour scheme chooser of KDE applications does. The platform theme of Kirigami reads the file, so every
/// colour set of every window, popup, and dialog follows it. No item needs its own colours.
///
/// Without a cover, without a song, with a cover that has no clear colour, and with the option off, the object is not active.
/// It then gives the property and the palette back, and the application uses the colours of the system.
///
/// The cover comes from the cover cache of the session: the file of the cache (or of the offline cover) when it exists, else one
/// request of the cache. The object makes no other request. A palette is kept for each cover id, so a song of the same album does not
/// start a new calculation. The colours stay while the next palette loads.
class DynamicTheme : public QObject
{
    Q_OBJECT
    /// True while the colours of a cover are in use.
    Q_PROPERTY(bool active READ active NOTIFY changed)

public:
    /// The session, the controller, and the settings must outlive the object.
    DynamicTheme(Session *session, PlaybackController *controller, AppSettings *settings, QObject *parent = nullptr);
    ~DynamicTheme() override;

    bool active() const
    {
        return m_palette.has_value();
    }

    /// The scheme in use (light or dark, as the system is). Null while the object is not active.
    const DynamicColors::Scheme *scheme() const;

    /// The number of palettes that the object calculated since it started. A palette from the memory does not count.
    int calculations() const
    {
        return m_calculations;
    }

    /// Use the dark or the light scheme, whatever the system says. An empty value follows the system again.
    void setSchemeOverride(std::optional<bool> dark);

    /// The sides of the cover files that the object looks for, in this order, before it asks the cache for a cover.
    static const QList<int> &lookupSizes();

Q_SIGNALS:
    void changed();

private:
    bool systemIsDark() const;
    /// Give the scheme in use to the application, or give the colours back to the system when there is none.
    void applyToApplication();
    /// Compare the wanted cover with the cover of the palette, and start a calculation when it is another cover.
    void refresh();
    void startCalculation(const QString &key, quint64 request);
    void calculate(const QString &key, quint64 request, const QString &file, const QByteArray &data);
    void finished(const QString &key, quint64 request, const std::optional<DynamicColors::Palette> &palette);
    void setPalette(const std::optional<DynamicColors::Palette> &palette);

    Session *m_session;
    PlaybackController *m_controller;
    AppSettings *m_settings;
    std::optional<DynamicColors::Palette> m_palette;
    /// The cover id of the song that the object follows. Empty when the object follows no cover.
    QString m_key;
    /// The number of the last request. An answer of an older request is dropped.
    quint64 m_request = 0;
    int m_calculations = 0;
    std::optional<bool> m_schemeOverride;
    bool m_dark = false;
    /// Where the scheme files are. The folder goes away with the object.
    QTemporaryDir m_files;
    /// The state before the first scheme: the property and the palette that the system had.
    bool m_applied = false;
    QVariant m_systemSchemePath;
    QPalette m_systemPalette;
    struct Entry {
        std::optional<DynamicColors::Palette> palette;
    };
    QCache<QString, Entry> m_cache{64};
};
} // namespace Araeplay
