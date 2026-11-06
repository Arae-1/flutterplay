# SPDX-License-Identifier: GPL-3.0-or-later
araeplay_add_test(tst_session SOURCE tst_session.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_appsettings SOURCE tst_appsettings.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_playback SOURCE tst_playback.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_search SOURCE tst_search.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_equalizerobject SOURCE tst_equalizerobject.cpp LIBS Araeplay::uiglue)
araeplay_add_test(tst_replaygainobject SOURCE tst_replaygainobject.cpp LIBS Araeplay::uiglue)
araeplay_add_test(tst_scrobbler SOURCE tst_scrobbler.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_annotations SOURCE tst_annotations.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_mpris SOURCE tst_mpris.cpp LIBS Araeplay::uiglue Araeplay::testing Qt6::DBus)
araeplay_add_test(tst_trayicon SOURCE tst_trayicon.cpp LIBS Araeplay::uiglue Araeplay::testing Qt6::DBus Qt6::Widgets)
set_tests_properties(tst_trayicon PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
araeplay_add_test(tst_globalshortcuts SOURCE tst_globalshortcuts.cpp LIBS Araeplay::uiglue Araeplay::testing Qt6::DBus Qt6::Widgets)
set_tests_properties(tst_globalshortcuts PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
araeplay_add_test(tst_windowactivity SOURCE tst_windowactivity.cpp LIBS Araeplay::uiglue Qt6::Gui)
araeplay_add_test(tst_notifier SOURCE tst_notifier.cpp LIBS Araeplay::uiglue Araeplay::testing)
araeplay_add_test(tst_streamformat SOURCE tst_streamformat.cpp LIBS Araeplay::uiglue)
