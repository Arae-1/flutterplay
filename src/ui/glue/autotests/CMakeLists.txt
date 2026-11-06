# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_session SOURCE tst_session.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_appsettings SOURCE tst_appsettings.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_playback SOURCE tst_playback.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_search SOURCE tst_search.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_equalizerobject SOURCE tst_equalizerobject.cpp LIBS Araeplay::uiglue)
araeplay_add_test(tst_replaygainobject SOURCE tst_replaygainobject.cpp LIBS Araeplay::uiglue)
araeplay_add_test(tst_scrobbler SOURCE tst_scrobbler.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_annotations SOURCE tst_annotations.cpp LIBS Araeplay::uiglue Araeplay::testing)
