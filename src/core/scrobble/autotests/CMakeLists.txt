# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_scrobblerule SOURCE tst_scrobblerule.cpp LIBS Araeplay::scrobble)
araeplay_add_test(tst_playtracker SOURCE tst_playtracker.cpp LIBS Araeplay::scrobble)
araeplay_add_test(tst_scrobblestore SOURCE tst_scrobblestore.cpp LIBS Araeplay::scrobble)
araeplay_add_test(tst_scrobblequeue SOURCE tst_scrobblequeue.cpp LIBS Araeplay::scrobble Araeplay::testing)
