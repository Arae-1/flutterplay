// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <KConfigGroup>
#include <KSharedConfig>

#include <QObject>
#include <QString>

namespace Araeplay
{
/// The settings of the window that the application remembers between runs. Each change is written to the file at once.
class AppSettings : public QObject
{
    Q_OBJECT
    /// The side panel on the right of the window is open.
    Q_PROPERTY(bool sidePanelVisible READ sidePanelVisible WRITE setSidePanelVisible NOTIFY sidePanelVisibleChanged)
    /// The id of the module that the side panel shows. Empty when the user did not select a module.
    Q_PROPERTY(QString sidePanelModule READ sidePanelModule WRITE setSidePanelModule NOTIFY sidePanelModuleChanged)

public:
    /// The settings are in the file of "config".
    explicit AppSettings(KSharedConfig::Ptr config, QObject *parent = nullptr);

    bool sidePanelVisible() const
    {
        return m_sidePanelVisible;
    }
    void setSidePanelVisible(bool visible);
    QString sidePanelModule() const
    {
        return m_sidePanelModule;
    }
    void setSidePanelModule(const QString &id);

Q_SIGNALS:
    void sidePanelVisibleChanged();
    void sidePanelModuleChanged();

private:
    KSharedConfig::Ptr m_config;
    KConfigGroup m_sidePanel;
    bool m_sidePanelVisible;
    QString m_sidePanelModule;
};
} // namespace Araeplay
