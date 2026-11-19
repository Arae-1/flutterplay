// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/sortoptions.h"

#include <KLocalizedString>

namespace Araeplay
{
SortOptions::SortOptions(QObject *parent)
    : QObject(parent)
{
}

QStringList SortOptions::fields(const QString &context)
{
    const auto value = sortContextFromName(context);
    return value ? sortFields(*value) : QStringList();
}

QString SortOptions::label(const QString &context, const QString &field)
{
    namespace F = SortField;
    if (field == F::Order) {
        return context == sortContextName(SortContext::PlaylistSongs) ? i18nc("@item:inlistbox sort order", "Playlist order") : i18nc("@item:inlistbox sort order", "Album order");
    }
    if (field == F::Name) {
        return i18nc("@item:inlistbox sort order", "Name");
    }
    if (field == F::Time) {
        return i18nc("@item:inlistbox sort order", "Time");
    }
    if (field == F::Title) {
        return i18nc("@item:inlistbox sort order", "Title");
    }
    if (field == F::Artist) {
        return i18nc("@item:inlistbox sort order", "Artist");
    }
    if (field == F::Album) {
        return i18nc("@item:inlistbox sort order", "Album");
    }
    if (field == F::Year) {
        return i18nc("@item:inlistbox sort order", "Year");
    }
    if (field == F::Added) {
        return i18nc("@item:inlistbox sort order", "Date added");
    }
    if (field == F::Plays) {
        return i18nc("@item:inlistbox sort order", "Play count");
    }
    if (field == F::Rating) {
        return i18nc("@item:inlistbox sort order", "Rating");
    }
    if (field == F::Albums) {
        return i18nc("@item:inlistbox sort order", "Album count");
    }
    if (field == F::Songs) {
        return i18nc("@item:inlistbox sort order", "Song count");
    }
    if (field == F::Duration) {
        return i18nc("@item:inlistbox sort order", "Duration");
    }
    if (field == F::Changed) {
        return i18nc("@item:inlistbox sort order", "Date changed");
    }
    if (field == F::Relevance) {
        return i18nc("@item:inlistbox sort order", "Best match");
    }
    return field;
}

QString SortOptions::listName(const QString &context)
{
    const auto value = sortContextFromName(context);
    return value ? sortListName(sortListOf(*value)) : QString();
}

SortSpec SortOptions::effective(const QString &context, const SortSpec &saved)
{
    const auto value = sortContextFromName(context);
    return value ? effectiveSort(*value, saved) : SortSpec();
}

SortSpec SortOptions::make(const QString &field, bool descending)
{
    return SortSpec{field, descending};
}
} // namespace Araeplay
