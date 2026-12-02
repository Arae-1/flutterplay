// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/visualiserfile.h"

#include "ui/shim/visualiserstore.h"

#include <KConfigGroup>
#include <KLocalizedString>

#include <QColor>

namespace Flutterplay
{
namespace
{
const QString kVisualiserGroup = QStringLiteral("Visualiser");
} // namespace

VisualiserFile::VisualiserFile(KSharedConfig::Ptr config)
    : m_config(std::move(config))
{
}

bool VisualiserFile::readBool(const QString &key, bool fallback) const
{
    return KConfigGroup(m_config, kVisualiserGroup).readEntry(key, fallback);
}

int VisualiserFile::readInt(const QString &key, int fallback) const
{
    return KConfigGroup(m_config, kVisualiserGroup).readEntry(key, fallback);
}

double VisualiserFile::readDouble(const QString &key, double fallback) const
{
    return KConfigGroup(m_config, kVisualiserGroup).readEntry(key, fallback);
}

QString VisualiserFile::readText(const QString &key, const QString &fallback) const
{
    return KConfigGroup(m_config, kVisualiserGroup).readEntry(key, fallback);
}

void VisualiserFile::writeBool(const QString &key, bool value) const
{
    KConfigGroup(m_config, kVisualiserGroup).writeEntry(key, value);
}

void VisualiserFile::writeInt(const QString &key, int value) const
{
    KConfigGroup(m_config, kVisualiserGroup).writeEntry(key, value);
}

void VisualiserFile::writeDouble(const QString &key, double value) const
{
    KConfigGroup(m_config, kVisualiserGroup).writeEntry(key, value);
}

void VisualiserFile::writeText(const QString &key, const QString &value) const
{
    KConfigGroup(m_config, kVisualiserGroup).writeEntry(key, value);
}

void VisualiserFile::sync() const
{
    m_config->sync();
}

namespace Shim
{
bool visualiserReadBool(const VisualiserFile &file, const QString &key, bool fallback)
{
    return file.readBool(key, fallback);
}

int visualiserReadInt(const VisualiserFile &file, const QString &key, int fallback)
{
    return file.readInt(key, fallback);
}

double visualiserReadDouble(const VisualiserFile &file, const QString &key, double fallback)
{
    return file.readDouble(key, fallback);
}

QString visualiserReadText(const VisualiserFile &file, const QString &key, const QString &fallback)
{
    return file.readText(key, fallback);
}

void visualiserWriteBool(const VisualiserFile &file, const QString &key, bool value)
{
    file.writeBool(key, value);
}

void visualiserWriteInt(const VisualiserFile &file, const QString &key, int value)
{
    file.writeInt(key, value);
}

void visualiserWriteDouble(const VisualiserFile &file, const QString &key, double value)
{
    file.writeDouble(key, value);
}

void visualiserWriteText(const VisualiserFile &file, const QString &key, const QString &value)
{
    file.writeText(key, value);
}

void visualiserSync(const VisualiserFile &file)
{
    file.sync();
}

bool visualiserColourValid(const QString &text)
{
    return QColor(text).isValid();
}

std::uint32_t visualiserColourArgb(const QString &text)
{
    return QColor(text).rgba();
}

QString visualiserStyleName(int style)
{
    // The order matches flutterplay_desktop_logic::visualiser::Style.
    switch (style) {
    case 0:
        return i18nc("@item:inlistbox visualiser style", "Bars");
    case 1:
        return i18nc("@item:inlistbox visualiser style", "Waveform");
    case 2:
        return i18nc("@item:inlistbox visualiser style", "Mirrored bars");
    case 3:
        return i18nc("@item:inlistbox visualiser style", "Segmented bars");
    case 4:
        return i18nc("@item:inlistbox visualiser style", "Smooth wave");
    case 5:
        return i18nc("@item:inlistbox visualiser style", "Mirrored wave");
    case 6:
        return i18nc("@item:inlistbox visualiser style", "Circular");
    case 7:
        return i18nc("@item:inlistbox visualiser style", "Stereo VU");
    case 8:
        return i18nc("@item:inlistbox visualiser style", "Dots");
    case 9:
        return i18nc("@item:inlistbox visualiser style", "Oscilloscope");
    default:
        return {};
    }
}
} // namespace Shim
} // namespace Flutterplay
