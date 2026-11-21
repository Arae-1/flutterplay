// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/dynamictheme.h"

#include "core/theme/dynamiccolors.h"
#include "core/theme/kdecolorscheme.h"

#include <QCryptographicHash>
#include <QFile>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QPalette>
#include <QStyleHints>
#include <QTemporaryDir>
#include <QVariant>

namespace Araeplay::Shim
{
namespace
{
/// The property of the application that names the colour scheme file. The platform theme of Kirigami and KColorSchemeManager use it.
constexpr const char *kSchemePathProperty = "KDE_COLOR_SCHEME_PATH";
} // namespace

/// The state of the writer: the folder of the scheme files, and the system state before the first scheme.
class SchemeWriter
{
public:
    ~SchemeWriter()
    {
        restore();
    }

    void apply(QRgb source, bool dark)
    {
        const auto palette = Araeplay::DynamicColors::fromSource(source);
        if (!palette) {
            restore();
            return;
        }
        const Araeplay::DynamicColors::Scheme &scheme = dark ? palette->dark : palette->light;
        if (!m_applied) {
            m_systemSchemePath = qApp->property(kSchemePathProperty);
            m_systemPalette = QGuiApplication::palette();
            m_applied = true;
        }
        // The platform theme keeps the files that it read, by their path. A scheme gets a file with its own name, so a changed scheme is
        // read again.
        const QByteArray content = Araeplay::KdeColorScheme::fileContent(scheme, QStringLiteral("araeplay"));
        const QString path = m_files.filePath(QString::fromLatin1(QCryptographicHash::hash(content, QCryptographicHash::Sha1).toHex()) + QStringLiteral(".colors"));
        if (!QFile::exists(path)) {
            QFile file(path);
            if (!file.open(QIODevice::WriteOnly) || file.write(content) != content.size()) {
                qWarning("The colour scheme file cannot be written.");
                return;
            }
        }
        qApp->setProperty(kSchemePathProperty, path);
        QGuiApplication::setPalette(Araeplay::KdeColorScheme::palette(scheme));
    }

    void restore()
    {
        if (m_applied) {
            qApp->setProperty(kSchemePathProperty, m_systemSchemePath);
            QGuiApplication::setPalette(m_systemPalette);
            m_applied = false;
        }
    }

private:
    QTemporaryDir m_files;
    bool m_applied = false;
    QVariant m_systemSchemePath;
    QPalette m_systemPalette;
};

int64_t coverSourceColour(const QString &file, rust::Slice<const uint8_t> data)
{
    const QImage image = file.isEmpty() ? QImage::fromData(data.data(), static_cast<int>(data.size())) : QImageReader(file).read();
    const auto source = Araeplay::DynamicColors::sourceColour(image);
    return source ? static_cast<int64_t>(*source) : -1;
}

bool systemColourSchemeIsDark()
{
    if (!qGuiApp) {
        return false;
    }
    if (!QGuiApplication::styleHints()) {
        return QGuiApplication::palette().color(QPalette::Window).lightness() < 128;
    }
    const Qt::ColorScheme system = QGuiApplication::styleHints()->colorScheme();
    if (system != Qt::ColorScheme::Unknown) {
        return system == Qt::ColorScheme::Dark;
    }
    return QGuiApplication::palette().color(QPalette::Window).lightness() < 128;
}

SchemeWriter *newSchemeWriter()
{
    return new SchemeWriter();
}

void deleteSchemeWriter(SchemeWriter *writer)
{
    delete writer;
}

void applyScheme(SchemeWriter *writer, uint32_t source, bool dark)
{
    writer->apply(source, dark);
}

void restoreScheme(SchemeWriter *writer)
{
    writer->restore();
}
} // namespace Araeplay::Shim
