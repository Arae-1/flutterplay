// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/appsettings.h"

namespace Araeplay
{
namespace
{
const QString kVisibleKey = QStringLiteral("Visible");
const QString kModuleKey = QStringLiteral("Module");
} // namespace

AppSettings::AppSettings(KSharedConfig::Ptr config, QObject *parent)
    : QObject(parent)
    , m_config(std::move(config))
    , m_sidePanel(m_config, QStringLiteral("SidePanel"))
    , m_sidePanelVisible(m_sidePanel.readEntry(kVisibleKey, false))
    , m_sidePanelModule(m_sidePanel.readEntry(kModuleKey, QString()))
{
}

void AppSettings::setSidePanelVisible(bool visible)
{
    if (m_sidePanelVisible != visible) {
        m_sidePanelVisible = visible;
        m_sidePanel.writeEntry(kVisibleKey, visible);
        m_config->sync();
        Q_EMIT sidePanelVisibleChanged();
    }
}

void AppSettings::setSidePanelModule(const QString &id)
{
    if (m_sidePanelModule != id) {
        m_sidePanelModule = id;
        m_sidePanel.writeEntry(kModuleKey, id);
        m_config->sync();
        Q_EMIT sidePanelModuleChanged();
    }
}
} // namespace Araeplay
