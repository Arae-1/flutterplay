# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_joinkey SOURCE tst_joinkey.cpp LIBS Araeplay::group)
araeplay_add_test(tst_clock SOURCE tst_clock.cpp LIBS Araeplay::group)
araeplay_add_test(tst_clocksync SOURCE tst_clocksync.cpp LIBS Araeplay::group)
araeplay_add_test(tst_driftcontroller SOURCE tst_driftcontroller.cpp LIBS Araeplay::group)
araeplay_add_test(tst_syncmath SOURCE tst_syncmath.cpp LIBS Araeplay::group)
araeplay_add_test(tst_delaymodel SOURCE tst_delaymodel.cpp LIBS Araeplay::group)
araeplay_add_test(tst_delayedchannel SOURCE tst_delayedchannel.cpp LIBS Araeplay::group)
araeplay_add_test(tst_syncsession SOURCE tst_syncsession.cpp LIBS Araeplay::group Araeplay::player)
