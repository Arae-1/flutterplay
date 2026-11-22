// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

#include <cstdint>

namespace Araeplay::Shim
{
/// The translated text for a text number of the Rust object Backend (the enum "Text" in rust/crates/araeplay-desktop-logic/src/backend.rs).
/// "detail" fills the place %1. "number" fills the place %1 of the text of an HTTP error. The shim has no logic: it only translates.
QString text(std::uint8_t id, const QString &detail, std::int32_t number);

/// Notification titles and bodies for the Rust object Notifier (the msgids of ui/glue/notifier.cpp, playback.cpp, and annotations.cpp).
QString notifierPlaybackFailedTitle();
QString notifierChangeNotSavedTitle();
QString notifierServerDidNotAnswerTitle();
QString notifierCannotPlayText(const QString &detail);
QString notifierStarFailedText(bool starred, const QString &name, const QString &reason);
QString notifierRatingFailedText(const QString &name, const QString &reason);
} // namespace Araeplay::Shim
