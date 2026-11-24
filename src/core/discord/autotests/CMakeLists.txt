# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_discordprotocol SOURCE tst_discordprotocol.cpp LIBS Araeplay::discord)
araeplay_add_test(tst_presencetext SOURCE tst_presencetext.cpp LIBS Araeplay::discord)
araeplay_add_test(tst_presenceactivity SOURCE tst_presenceactivity.cpp LIBS Araeplay::discord)
araeplay_add_test(tst_discordclient SOURCE tst_discordclient.cpp LIBS Araeplay::discord)
araeplay_add_test(tst_presenceobserver SOURCE tst_presenceobserver.cpp LIBS Araeplay::discord Araeplay::queue Araeplay::testing)
