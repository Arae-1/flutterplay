# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_cachepolicy SOURCE tst_cachepolicy.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinesettings SOURCE tst_offlinesettings.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinestorage SOURCE tst_offlinestorage.cpp LIBS Araeplay::offline)
araeplay_add_test(tst_offlinestore SOURCE tst_offlinestore.cpp LIBS Araeplay::offline)
