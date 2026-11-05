# SPDX-License-Identifier: GPL-3.0-or-later
# The module "Aero": the Theme singleton and the drawing parts of the visual style.
set_source_files_properties(Theme.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)

qt_add_qml_module(araeplay_aero
    URI Aero
    VERSION 1.0
    STATIC
    QML_FILES
        Theme.qml
        Backdrop.qml
        GlassPanel.qml
        GlossRect.qml
        Glyph.qml)
