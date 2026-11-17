# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_song SOURCE tst_song.cpp LIBS Araeplay::library)
araeplay_add_test(tst_librarystore SOURCE tst_librarystore.cpp LIBS Araeplay::library)
araeplay_add_test(tst_librarysync SOURCE tst_librarysync.cpp LIBS Araeplay::library Araeplay::testing)
araeplay_add_test(tst_profilestore SOURCE tst_profilestore.cpp LIBS Araeplay::library)
araeplay_add_test(tst_librarymodel SOURCE tst_librarymodel.cpp LIBS Araeplay::library)
araeplay_add_test(tst_coverartcache SOURCE tst_coverartcache.cpp LIBS Araeplay::library Araeplay::testing)
araeplay_add_test(tst_libraryservice SOURCE tst_libraryservice.cpp LIBS Araeplay::library)
araeplay_add_test(tst_playqueuecopystore SOURCE tst_playqueuecopystore.cpp LIBS Araeplay::library)
