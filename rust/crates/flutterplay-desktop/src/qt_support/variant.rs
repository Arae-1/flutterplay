//! Songs, albums, and artists as `QVariantMap` and `QVariant`. The keys are the property names of the C++ gadgets (see `fields.rs`).

use cxx_qt_lib::{QMap, QMapPair_QString_QVariant, QString, QVariant};
use flutterplay_desktop_logic::fields::{
    FieldValue, album_fields, artist_fields, genre_fields, playlist_fields, song_fields,
};
use flutterplay_types::{Album, Artist, Genre, Playlist, Song};

/// A `QVariantMap`.
pub type VariantMap = QMap<QMapPair_QString_QVariant>;

/// The value of a field as a `QVariant`.
pub fn field_variant(value: FieldValue<'_>) -> QVariant {
    match value {
        FieldValue::Text(text) => QVariant::from(&QString::from(text)),
        FieldValue::Int(number) => QVariant::from(&number),
        FieldValue::Long(number) => QVariant::from(&number),
        FieldValue::Real(number) => QVariant::from(&number),
        FieldValue::Bool(flag) => QVariant::from(&flag),
    }
}

/// The fields of a record as a `QVariantMap` with the names of the fields.
pub fn map_of(fields: Vec<(&'static str, FieldValue<'_>)>) -> VariantMap {
    let mut map = VariantMap::default();
    for (name, value) in fields {
        map.insert(QString::from(name), field_variant(value));
    }
    map
}

/// A song with the ReplayGain values.
pub fn song_map(song: &Song) -> VariantMap {
    map_of(song_fields(song))
}

pub fn album_map(album: &Album) -> VariantMap {
    map_of(album_fields(album))
}

pub fn artist_map(artist: &Artist) -> VariantMap {
    map_of(artist_fields(artist))
}

pub fn genre_map(genre: &Genre) -> VariantMap {
    map_of(genre_fields(genre))
}

pub fn playlist_map(playlist: &Playlist) -> VariantMap {
    map_of(playlist_fields(playlist))
}
