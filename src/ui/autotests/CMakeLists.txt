# SPDX-License-Identifier: GPL-3.0-or-later
# Renders every page of the application offscreen. With ARAEPLAY_SHOT_DIR set, the test also saves the images.
# The test is not defined with araeplay_add_test(): the QML module of the application needs the keyword form of
# target_link_libraries(), and ecm_add_test() uses the plain form.
add_executable(tst_uirender tst_uirender.cpp)
araeplay_add_app_qml(tst_uirender)
target_link_libraries(tst_uirender PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uirender COMMAND tst_uirender)
set_tests_properties(tst_uirender PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# Acts as a user does: key presses and clicks in the window, and the navigation between pages.
add_executable(tst_uinavigation tst_uinavigation.cpp)
araeplay_add_app_qml(tst_uinavigation)
target_link_libraries(tst_uinavigation PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uinavigation COMMAND tst_uinavigation)
set_tests_properties(tst_uinavigation PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The sort control of the lists.
add_executable(tst_uisort tst_uisort.cpp)
araeplay_add_app_qml(tst_uisort)
target_link_libraries(tst_uisort PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uisort COMMAND tst_uisort)
set_tests_properties(tst_uisort PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The speed button and its popup.
add_executable(tst_uispeed tst_uispeed.cpp)
araeplay_add_app_qml(tst_uispeed)
target_link_libraries(tst_uispeed PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uispeed COMMAND tst_uispeed)
set_tests_properties(tst_uispeed PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The colours from the cover art of the song that plays.
add_executable(tst_uidynamictheme tst_uidynamictheme.cpp)
araeplay_add_app_qml(tst_uidynamictheme)
target_link_libraries(tst_uidynamictheme PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uidynamictheme COMMAND tst_uidynamictheme)
set_tests_properties(tst_uidynamictheme PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The links on the names of artists, albums, and songs.
add_executable(tst_uilinks tst_uilinks.cpp)
araeplay_add_app_qml(tst_uilinks)
target_link_libraries(tst_uilinks PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uilinks COMMAND tst_uilinks)
set_tests_properties(tst_uilinks PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# Counts the requests for cover images while the layout changes.
add_executable(tst_uicoverrequests tst_uicoverrequests.cpp)
araeplay_add_app_qml(tst_uicoverrequests)
target_link_libraries(tst_uicoverrequests PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uicoverrequests COMMAND tst_uicoverrequests)
set_tests_properties(tst_uicoverrequests PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The settings window: the pages of the categories and their options.
add_executable(tst_uisettings tst_uisettings.cpp)
araeplay_add_app_qml(tst_uisettings)
target_link_libraries(tst_uisettings PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uisettings COMMAND tst_uisettings)
set_tests_properties(tst_uisettings PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The mini player: the window, its state, its controls, and its images.
add_executable(tst_uiminiplayer tst_uiminiplayer.cpp)
araeplay_add_app_qml(tst_uiminiplayer)
target_link_libraries(tst_uiminiplayer PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uiminiplayer COMMAND tst_uiminiplayer)
set_tests_properties(tst_uiminiplayer PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The group interface: the page, the dialogs, the bar, and the queue in a group. A second device runs in the same process.
add_executable(tst_uigroup tst_uigroup.cpp)
araeplay_add_app_qml(tst_uigroup)
target_link_libraries(tst_uigroup PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uigroup COMMAND tst_uigroup)
set_tests_properties(tst_uigroup PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The dialogs of Kirigami that the pages make: none of them makes a binding loop.
add_executable(tst_uidialogs tst_uidialogs.cpp)
araeplay_add_app_qml(tst_uidialogs)
target_link_libraries(tst_uidialogs PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uidialogs COMMAND tst_uidialogs)
set_tests_properties(tst_uidialogs PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The layout of every page at different window widths: no item reaches beyond the window.
add_executable(tst_uilayout tst_uilayout.cpp)
araeplay_add_app_qml(tst_uilayout)
target_link_libraries(tst_uilayout PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uilayout COMMAND tst_uilayout)
set_tests_properties(tst_uilayout PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The sidebar shows each entry once at every window width.
add_executable(tst_uisidebar tst_uisidebar.cpp)
araeplay_add_app_qml(tst_uisidebar)
target_link_libraries(tst_uisidebar PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uisidebar COMMAND tst_uisidebar)
set_tests_properties(tst_uisidebar PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The side panel: resizing, the saved width, the tabs, and a guard against a width loop.
add_executable(tst_uipanel tst_uipanel.cpp)
araeplay_add_app_qml(tst_uipanel)
target_link_libraries(tst_uipanel PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uipanel COMMAND tst_uipanel)
set_tests_properties(tst_uipanel PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The module "Lyrics" of the side panel: the lookup, the display, the seek, and the follow of the position.
add_executable(tst_uilyrics tst_uilyrics.cpp)
araeplay_add_app_qml(tst_uilyrics)
target_link_libraries(tst_uilyrics PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uilyrics COMMAND tst_uilyrics)
set_tests_properties(tst_uilyrics PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The queue: the times, the clock times, the covers of the rows, and the cover of a song in a group.
add_executable(tst_uiqueue tst_uiqueue.cpp)
araeplay_add_app_qml(tst_uiqueue)
target_link_libraries(tst_uiqueue PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uiqueue COMMAND tst_uiqueue)
set_tests_properties(tst_uiqueue PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The playlists: owned and shared playlists, creating, renaming, deleting, reordering, and code import.
add_executable(tst_uiplaylists tst_uiplaylists.cpp)
araeplay_add_app_qml(tst_uiplaylists)
target_link_libraries(tst_uiplaylists PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uiplaylists COMMAND tst_uiplaylists)
set_tests_properties(tst_uiplaylists PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The mouse wheel moves the lists and the grids by the same distance as the system setting says.
add_executable(tst_uiwheel tst_uiwheel.cpp)
araeplay_add_app_qml(tst_uiwheel)
target_link_libraries(tst_uiwheel PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uiwheel COMMAND tst_uiwheel)
set_tests_properties(tst_uiwheel PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The start of an album and the change of a song: the timeline from the request to the first audio, and the stalls of the event loop.
add_executable(tst_uistart tst_uistart.cpp)
araeplay_add_app_qml(tst_uistart)
target_link_libraries(tst_uistart PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uistart COMMAND tst_uistart)
set_tests_properties(tst_uistart PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The offline interface: the menu items, the page action, the folder dialog, and the state icons.
add_executable(tst_uioffline tst_uioffline.cpp)
araeplay_add_app_qml(tst_uioffline)
target_link_libraries(tst_uioffline PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uioffline COMMAND tst_uioffline)
set_tests_properties(tst_uioffline PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")

# The strip of the visualiser in the bar and its settings page.
add_executable(tst_uivisualiser tst_uivisualiser.cpp)
araeplay_add_app_qml(tst_uivisualiser)
target_link_libraries(tst_uivisualiser PRIVATE
    Araeplay::testing
    Araeplay::integration
    Qt6::Test
    Qt6::Widgets
    KF6::I18n
    KF6::I18nQml
    KF6::IconThemes)
add_test(NAME tst_uivisualiser COMMAND tst_uivisualiser)
set_tests_properties(tst_uivisualiser PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent")
