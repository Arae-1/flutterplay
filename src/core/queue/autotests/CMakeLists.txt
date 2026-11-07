# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_playqueuemodel SOURCE tst_playqueuemodel.cpp LIBS Araeplay::queue Qt6::Gui)
araeplay_add_test(tst_playqueuesync SOURCE tst_playqueuesync.cpp LIBS Araeplay::queue Araeplay::api Araeplay::testing)
araeplay_add_test(tst_shuffle SOURCE tst_shuffle.cpp LIBS Araeplay::queue)
araeplay_add_test(tst_queuecode SOURCE tst_queuecode.cpp LIBS Araeplay::queue)
