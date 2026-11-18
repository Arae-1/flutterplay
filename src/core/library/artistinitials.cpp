// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/artistinitials.h"

#include <QChar>
#include <QList>

namespace Araeplay
{
namespace
{
constexpr int kMaxInitials = 2;
} // namespace

QString artistInitials(const QString &name)
{
    // Work with whole code points, so a letter outside the basic plane stays in one piece.
    const QList<uint> points = name.toUcs4();
    QString initials;
    int count = 0;
    bool wordHasInitial = false; // True from the first letter or digit of a word to the end of the word.
    for (const uint point : points) {
        if (QChar::isSpace(point)) {
            wordHasInitial = false;
        } else if (!wordHasInitial && QChar::isLetterOrNumber(point)) {
            const char32_t upper = QChar::toUpper(point);
            initials += QString::fromUcs4(&upper, 1);
            wordHasInitial = true;
            if (++count == kMaxInitials) {
                break;
            }
        }
    }
    return initials;
}
} // namespace Araeplay
