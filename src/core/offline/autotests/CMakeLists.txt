# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_offlineerror SOURCE tst_offlineerror.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinelocalfiles SOURCE tst_offlinelocalfiles.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinesettings SOURCE tst_offlinesettings.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinestorage SOURCE tst_offlinestorage.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinestore SOURCE tst_offlinestore.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinedownloader SOURCE tst_offlinedownloader.cpp LIBS Araeplay::offline Araeplay::testing)
araeplay_add_test(tst_offlinemanager SOURCE tst_offlinemanager.cpp LIBS Araeplay::offline Araeplay::testing)
araeplay_add_test(tst_offlinemode SOURCE tst_offlinemode.cpp LIBS Araeplay::offline Araeplay::testing)
