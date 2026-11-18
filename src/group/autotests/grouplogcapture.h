// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QLoggingCategory>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// Collects the warnings of the category araeplay.group while it lives.
class GroupLogCapture
{
public:
    GroupLogCapture()
    {
        s_lines = &m_lines;
        s_previous = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &context, const QString &message) {
            if (type == QtWarningMsg && context.category && QLatin1String(context.category) == QLatin1String("araeplay.group")) {
                s_lines->append(message);
            } else if (s_previous) {
                s_previous(type, context, message);
            }
        });
    }
    ~GroupLogCapture()
    {
        qInstallMessageHandler(s_previous);
        s_lines = nullptr;
    }
    QString text() const
    {
        return m_lines.join(QLatin1Char('\n'));
    }

private:
    QStringList m_lines;
    static inline QStringList *s_lines = nullptr;
    static inline QtMessageHandler s_previous = nullptr;
};
} // namespace Araeplay
