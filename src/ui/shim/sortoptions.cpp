// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/sortoptions.h"

#include "flutterplay_desktop/src/sort_options.cxx.h"
#include "ui/shim/listtexts.h"

#include <cstdint>

namespace Flutterplay::Rust
{
namespace
{
QString toQt(const rust::String &text)
{
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

rust::String toRust(const QString &text)
{
    const QByteArray utf8 = text.toUtf8();
    return rust::String(utf8.constData(), static_cast<std::size_t>(utf8.size()));
}
} // namespace

SortOptions::SortOptions(QObject *parent)
    : QObject(parent)
{
}

QStringList SortOptions::fields(const QString &context)
{
    const QByteArray name = context.toUtf8();
    const rust::Vec<rust::String> names = SortRules::sort_fields(rust::Str(name.constData(), static_cast<std::size_t>(name.size())));
    QStringList result;
    for (const rust::String &field : names) {
        result.append(toQt(field));
    }
    return result;
}

QString SortOptions::label(const QString &context, const QString &field)
{
    const QByteArray contextName = context.toUtf8();
    const QByteArray fieldName = field.toUtf8();
    const std::int32_t key = SortRules::sort_label_key(rust::Str(contextName.constData(), static_cast<std::size_t>(contextName.size())),
                                                       rust::Str(fieldName.constData(), static_cast<std::size_t>(fieldName.size())));
    // A field with no text gives the field itself.
    return key < 0 ? field : Shim::sortFieldText(static_cast<std::uint8_t>(key));
}

QString SortOptions::listName(const QString &context)
{
    const QByteArray name = context.toUtf8();
    return toQt(SortRules::sort_list_name(rust::Str(name.constData(), static_cast<std::size_t>(name.size()))));
}

SortSpec SortOptions::effective(const QString &context, const SortSpec &saved)
{
    const QByteArray name = context.toUtf8();
    const SortRules::SortOrder given{toRust(saved.field), saved.descending};
    const SortRules::SortOrder order = SortRules::sort_effective(rust::Str(name.constData(), static_cast<std::size_t>(name.size())), given);
    SortSpec result;
    result.field = toQt(order.field);
    result.descending = order.descending;
    return result;
}

SortSpec SortOptions::make(const QString &field, bool descending)
{
    SortSpec result;
    result.field = field;
    result.descending = descending;
    return result;
}
} // namespace Flutterplay::Rust
