# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_lrcparser SOURCE tst_lrcparser.cpp LIBS Araeplay::lyrics)
araeplay_add_test(tst_lyrics SOURCE tst_lyrics.cpp LIBS Araeplay::lyrics)
araeplay_add_test(tst_lyricsservice SOURCE tst_lyricsservice.cpp LIBS Araeplay::lyrics Araeplay::testing)
