// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// The initials of an artist name for the placeholder of an artist image: the first letter or digit of each of the first two words,
/// in upper case. A word without a letter or a digit gives nothing. The result is empty when the name has no such word.
QString artistInitials(const QString &name);
} // namespace Araeplay
