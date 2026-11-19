# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_serverprofile SOURCE tst_serverprofile.cpp LIBS Araeplay::api)
araeplay_add_test(tst_redaction SOURCE tst_redaction.cpp LIBS Araeplay::api)
araeplay_add_test(tst_subsonicauth SOURCE tst_subsonicauth.cpp LIBS Araeplay::api)
araeplay_add_test(tst_subsonicparser SOURCE tst_subsonicparser.cpp LIBS Araeplay::api)
araeplay_add_test(tst_subsonicclient SOURCE tst_subsonicclient.cpp LIBS Araeplay::api Araeplay::testing)
araeplay_add_test(tst_nativeclient SOURCE tst_nativeclient.cpp LIBS Araeplay::api Araeplay::testing)
araeplay_add_test(tst_htmltext SOURCE tst_htmltext.cpp LIBS Araeplay::api)
