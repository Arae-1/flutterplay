// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// The plain text of a piece of HTML that a server sends, for example the biography of an artist.
///
/// The tags are removed and the text of a link stays. A line break (<br>) and the end of a paragraph or of a list item give a line break.
/// The content of <script> and <style> is removed. The entities (&amp;, &lt;, &gt;, &quot;, &apos;, &nbsp;, and the numeric ones) give their characters.
/// A "<" that does not start a tag stays as it is. White space inside a line is not changed. More than one empty line become one empty line,
/// and the lines at the start and at the end go away.
///
/// The function is for text that the user reads. The result is never HTML again, so a tag in it is text.
QString plainTextFromHtml(const QString &html);
} // namespace Araeplay
