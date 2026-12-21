// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/dynamictheme.h"

#include <QBuffer>
#include <QColor>
#include <QCryptographicHash>
#include <QFile>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QPalette>
#include <QStyleHints>
#include <QTemporaryDir>
#include <QVariant>

#include <algorithm>
#include <cstddef>

namespace Flutterplay::Shim
{
namespace
{
/// The property of the application that names the colour scheme file. The platform theme of Kirigami and KColorSchemeManager use it.
constexpr const char *kSchemePathProperty = "KDE_COLOR_SCHEME_PATH";
/// The number of roles expected from `flutterplay_theme::QtPalette::to_array()`.
constexpr std::size_t kPaletteRoleCount = 18;

/// Decode an image at most `targetSize` on its longest side, asking the reader to downscale during decode when possible.
QImage decodeScaled(QImageReader &reader, int targetSize)
{
    reader.setAutoTransform(true);
    const QSize orig = reader.size();
    if (orig.isValid() && targetSize > 0 && (orig.width() > targetSize || orig.height() > targetSize)) {
        reader.setScaledSize(orig.scaled(targetSize, targetSize, Qt::KeepAspectRatio));
    }
    QImage image = reader.read();
    if (!image.isNull() && targetSize > 0 && std::max(image.width(), image.height()) > targetSize) {
        image = image.scaled(targetSize, targetSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return image;
}
} // namespace

/// The state of the writer: the folder of the scheme files, and the system state before the first scheme.
class SchemeWriter
{
public:
    ~SchemeWriter()
    {
        restore();
    }

    void apply(rust::Slice<const uint8_t> fileContent, rust::Slice<const uint32_t> paletteRoles)
    {
        if (paletteRoles.size() != kPaletteRoleCount) {
            return;
        }
        if (!m_applied) {
            m_systemSchemePath = qApp->property(kSchemePathProperty);
            m_systemPalette = QGuiApplication::palette();
            m_applied = true;
        }
        // The platform theme keeps the files that it read, by their path. A scheme gets a file with its own name, so a changed scheme is
        // read again.
        const QByteArray content = QByteArray::fromRawData(reinterpret_cast<const char *>(fileContent.data()), static_cast<qsizetype>(fileContent.size()));
        const QString path = m_files.filePath(QString::fromLatin1(QCryptographicHash::hash(content, QCryptographicHash::Sha1).toHex()) + QStringLiteral(".colors"));
        if (!QFile::exists(path)) {
            QFile file(path);
            if (!file.open(QIODevice::WriteOnly) || file.write(content) != content.size()) {
                qWarning("The colour scheme file cannot be written.");
                return;
            }
        }
        qApp->setProperty(kSchemePathProperty, path);
        const auto color = [&paletteRoles](std::size_t index) {
            return QColor::fromRgb(paletteRoles[index]);
        };
        // Positional order matches `flutterplay_theme::QtPalette::to_array()`.
        QPalette palette(color(6), color(0));
        palette.setColor(QPalette::Window, color(0));
        palette.setColor(QPalette::WindowText, color(1));
        palette.setColor(QPalette::Base, color(2));
        palette.setColor(QPalette::AlternateBase, color(3));
        palette.setColor(QPalette::Text, color(4));
        palette.setColor(QPalette::PlaceholderText, color(5));
        palette.setColor(QPalette::Button, color(6));
        palette.setColor(QPalette::ButtonText, color(7));
        palette.setColor(QPalette::Highlight, color(8));
        palette.setColor(QPalette::HighlightedText, color(9));
        palette.setColor(QPalette::Link, color(10));
        palette.setColor(QPalette::LinkVisited, color(11));
        palette.setColor(QPalette::ToolTipBase, color(12));
        palette.setColor(QPalette::ToolTipText, color(13));
        palette.setColor(QPalette::BrightText, color(14));
        palette.setColor(QPalette::Disabled, QPalette::WindowText, color(15));
        palette.setColor(QPalette::Disabled, QPalette::Text, color(16));
        palette.setColor(QPalette::Disabled, QPalette::ButtonText, color(17));
        QGuiApplication::setPalette(palette);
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

rust::Vec<uint8_t> decodeCoverSample(const QString &file, rust::Slice<const uint8_t> data, uint32_t maxSide, uint32_t &width, uint32_t &height)
{
    const int side = static_cast<int>(maxSide);
    QImage sample;
    if (file.isEmpty()) {
        const QByteArray raw = QByteArray::fromRawData(reinterpret_cast<const char *>(data.data()), static_cast<qsizetype>(data.size()));
        QBuffer buffer;
        buffer.setData(raw);
        buffer.open(QIODevice::ReadOnly);
        QImageReader reader(&buffer);
        sample = decodeScaled(reader, side);
    } else {
        QImageReader reader(file);
        sample = decodeScaled(reader, side);
    }
    if (sample.isNull()) {
        return {};
    }
    // Bytes in the order red, green, blue, alpha, not premultiplied. A line of this format has no padding.
    sample = sample.convertToFormat(QImage::Format_RGBA8888);
    width = static_cast<uint32_t>(sample.width());
    height = static_cast<uint32_t>(sample.height());
    const auto size = static_cast<std::size_t>(width) * height * 4;
    if (sample.sizeInBytes() != static_cast<qsizetype>(size)) {
        return {};
    }
    rust::Vec<uint8_t> rgba;
    rgba.reserve(size);
    const uint8_t *bits = sample.constBits();
    for (std::size_t i = 0; i < size; ++i) {
        rgba.push_back(bits[i]);
    }
    return rgba;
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

void applyScheme(SchemeWriter *writer, rust::Slice<const uint8_t> fileContent, rust::Slice<const uint32_t> paletteRoles)
{
    writer->apply(fileContent, paletteRoles);
}

void restoreScheme(SchemeWriter *writer)
{
    writer->restore();
}
} // namespace Flutterplay::Shim
