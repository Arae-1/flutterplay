# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_mpvlink SOURCE tst_mpvlink.cpp LIBS Araeplay::player)
araeplay_add_test(tst_playbackstate SOURCE tst_playbackstate.cpp LIBS Araeplay::player)
araeplay_add_test(tst_clicktrack SOURCE tst_clicktrack.cpp LIBS Araeplay::player)
araeplay_add_test(tst_mpvplayer SOURCE tst_mpvplayer.cpp LIBS Araeplay::player)
araeplay_add_test(tst_logredaction SOURCE tst_logredaction.cpp LIBS Araeplay::player)
araeplay_add_test(tst_playbackcontroller SOURCE tst_playbackcontroller.cpp LIBS Araeplay::player Araeplay::queue)
araeplay_add_test(tst_streamplayback SOURCE tst_streamplayback.cpp LIBS Araeplay::player Araeplay::api Araeplay::testing)
araeplay_add_test(tst_gaplessplayback SOURCE tst_gaplessplayback.cpp LIBS Araeplay::player Araeplay::queue)
