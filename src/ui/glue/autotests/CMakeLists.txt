# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_session SOURCE tst_session.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_playback SOURCE tst_playback.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_search SOURCE tst_search.cpp LIBS Araeplay::uiglue Araeplay::testing)
