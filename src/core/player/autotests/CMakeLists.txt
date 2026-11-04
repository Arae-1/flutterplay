# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_mpvlink SOURCE tst_mpvlink.cpp LIBS Araeplay::player)
araeplay_add_test(tst_playbackstate SOURCE tst_playbackstate.cpp LIBS Araeplay::player)
araeplay_add_test(tst_clicktrack SOURCE tst_clicktrack.cpp LIBS Araeplay::player)
araeplay_add_test(tst_mpvplayer SOURCE tst_mpvplayer.cpp LIBS Araeplay::player)
