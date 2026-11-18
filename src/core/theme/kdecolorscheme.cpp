// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/kdecolorscheme.h"

#include <QColor>
#include <QString>

namespace Araeplay::KdeColorScheme
{
namespace
{
QString rgb(QRgb colour)
{
    return QStringLiteral("%1,%2,%3").arg(qRed(colour)).arg(qGreen(colour)).arg(qBlue(colour));
}

void appendSet(QString &out, const QString &group, const DynamicColors::ColorSet &set)
{
    const auto line = [&out](const char *key, QRgb colour) {
        out += QLatin1String(key) + QLatin1Char('=') + rgb(colour) + QLatin1Char('\n');
    };
    out += QLatin1String("[Colors:") + group + QLatin1String("]\n");
    line("BackgroundNormal", set.background);
    line("BackgroundAlternate", set.alternateBackground);
    line("BackgroundActive", set.accent);
    line("BackgroundLink", set.link);
    line("BackgroundVisited", set.visitedLink);
    line("BackgroundNegative", set.negativeText);
    line("BackgroundNeutral", set.neutralText);
    line("BackgroundPositive", set.positiveText);
    line("ForegroundNormal", set.text);
    line("ForegroundInactive", set.secondaryText);
    line("ForegroundActive", set.accent);
    line("ForegroundLink", set.link);
    line("ForegroundVisited", set.visitedLink);
    line("ForegroundNegative", set.negativeText);
    line("ForegroundNeutral", set.neutralText);
    line("ForegroundPositive", set.positiveText);
    line("DecorationFocus", set.accent);
    line("DecorationHover", set.accent);
    out += QLatin1Char('\n');
}
} // namespace

QByteArray fileContent(const DynamicColors::Scheme &scheme, const QString &name)
{
    QString out;
    out += QLatin1String("[General]\nColorScheme=") + name + QLatin1String("\nName=") + name + QLatin1String("\n\n");
    appendSet(out, QStringLiteral("View"), scheme.view);
    appendSet(out, QStringLiteral("Window"), scheme.window);
    appendSet(out, QStringLiteral("Button"), scheme.button);
    appendSet(out, QStringLiteral("Selection"), scheme.selection);
    appendSet(out, QStringLiteral("Tooltip"), scheme.tooltip);
    appendSet(out, QStringLiteral("Complementary"), scheme.tooltip);
    appendSet(out, QStringLiteral("Header"), scheme.header);
    // The disabled state fades the text toward the background. The other effects are off. The inactive state changes nothing.
    out += QStringLiteral("[ColorEffects:Disabled]\nColor=0,0,0\nColorAmount=0\nColorEffect=0\nContrastAmount=%1\nContrastEffect=1\nIntensityAmount=0\nIntensityEffect=0\n\n")
               .arg(scheme.disabledFade, 0, 'f', 3);
    out += QStringLiteral("[ColorEffects:Inactive]\nChangeSelectionColor=false\nColor=0,0,0\nColorAmount=0\nColorEffect=0\nContrastAmount=0\nContrastEffect=0\nEnable=false\nIntensityAmount=0\nIntensityEffect=0\n");
    return out.toUtf8();
}

QPalette palette(const DynamicColors::Scheme &scheme)
{
    QPalette palette(QColor::fromRgb(scheme.button.background), QColor::fromRgb(scheme.window.background));
    const auto set = [&palette](QPalette::ColorRole role, QRgb colour) {
        palette.setColor(role, QColor::fromRgb(colour));
    };
    set(QPalette::Window, scheme.window.background);
    set(QPalette::WindowText, scheme.window.text);
    set(QPalette::Base, scheme.view.background);
    set(QPalette::AlternateBase, scheme.view.alternateBackground);
    set(QPalette::Text, scheme.view.text);
    set(QPalette::PlaceholderText, scheme.view.secondaryText);
    set(QPalette::Button, scheme.button.background);
    set(QPalette::ButtonText, scheme.button.text);
    set(QPalette::Highlight, scheme.selection.background);
    set(QPalette::HighlightedText, scheme.selection.text);
    set(QPalette::Link, scheme.window.link);
    set(QPalette::LinkVisited, scheme.window.visitedLink);
    set(QPalette::ToolTipBase, scheme.tooltip.background);
    set(QPalette::ToolTipText, scheme.tooltip.text);
    set(QPalette::BrightText, scheme.window.text);
    const auto disabled = [&palette, &scheme](QPalette::ColorRole role, const DynamicColors::ColorSet &colours) {
        palette.setColor(QPalette::Disabled, role, QColor::fromRgb(DynamicColors::fadedText(colours.text, colours.background, scheme.disabledFade)));
    };
    disabled(QPalette::WindowText, scheme.window);
    disabled(QPalette::Text, scheme.view);
    disabled(QPalette::ButtonText, scheme.button);
    return palette;
}
} // namespace Araeplay::KdeColorScheme
