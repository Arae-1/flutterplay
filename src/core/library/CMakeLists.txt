# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_module(library
    SOURCES
        artistinfostore.cpp
        artistinitials.cpp
        coverartcache.cpp
        homeliststore.cpp
        librarymodel.cpp
        libraryquery.cpp
        libraryservice.cpp
        librarystore.cpp
        librarysync.cpp
        listeningstatsstore.cpp
        playhistorystore.cpp
        playqueuecopystore.cpp
        profilestore.cpp
        song.cpp
        sortspec.cpp
        sqlmigrations.cpp
    PUBLIC_LIBS Araeplay::api Qt6::Core Qt6::Sql)

# The schema migrations. The file names give the order. Do not change a migration that a release has used.
qt_add_resources(araeplay_library araeplay_library_migrations
    PREFIX /araeplay/library
    FILES
        migrations/0001_initial.sql
        migrations/0002_genre_nocase_indexes.sql
        migrations/0003_offline_cache.sql
        migrations/0004_song_updated_at.sql
        migrations/0005_offline_part_validator.sql
        migrations/0006_write_queue.sql
        migrations/0007_play_queue_copy.sql
        migrations/0008_write_queue_sending.sql
        migrations/0009_sort_keys.sql
        migrations/0010_home_lists.sql
        migrations/0011_artist_info.sql
        migrations/0012_play_history.sql
        profile_migrations/0001_initial.sql
        profile_migrations/0002_plain_http_confirmation.sql
        profile_migrations/0003_profile_name.sql
        profile_migrations/0004_scrobble_queue.sql)

if(BUILD_TESTING)
    add_subdirectory(autotests)
endif()
