# SPDX-License-Identifier: GPL-3.0-or-later
# The style module "AeroStyle": a Qt Quick Controls style on top of the Basic style.
qt_add_qml_module(araeplay_aerostyle
    URI AeroStyle
    VERSION 2.15
    STATIC
    IMPORTS Aero
    QML_FILES
        ApplicationWindow.qml
        BusyIndicator.qml
        Button.qml
        Dialog.qml
        ItemDelegate.qml
        Label.qml
        Popup.qml
        ProgressBar.qml
        RoundButton.qml
        ScrollBar.qml
        Slider.qml
        TabBar.qml
        TabButton.qml
        TextField.qml
        ToolBar.qml
        ToolButton.qml
        ToolTip.qml)
target_link_libraries(araeplay_aerostyle PRIVATE Qt6::QuickControls2)
