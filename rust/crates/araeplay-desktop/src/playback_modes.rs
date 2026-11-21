//! `PlaybackModes`, the play modes of the queue that are not the shuffle switch and not the repeat mode. It is the Rust port of the C++
//! class `PlaybackModes` (`src/core/queue/playbackmodes.h`).
//!
//! The object only holds values. The rules (the clamp of the repeat count, the signal on a change) are in `araeplay_queue::PlaybackModes`.
//! The object sends a signal only when a value changes, as the C++ setters do.
//!
//! NAMES. The C++ class `PlaybackModes` is still in the program until the cutover ends, so this class is in the namespace `Araeplay::Rust`.
//! The enum is `PlaybackModesShuffleStyle` (a Rust enum name must be unique in C++). QML sees the bare name `ShuffleStyle` through the
//! shim `PlaybackModesEnums` (`src/ui/shim/enums.h`).

use std::pin::Pin;

use std::sync::mpsc::Sender;

use araeplay_core::Command;
use araeplay_queue::{PlaybackModes as Modes, ShuffleStyle};
use cxx_qt::CxxQtType;

#[cxx_qt::bridge]
mod ffi {
    /// The way that the shuffle puts the songs in order. The values are those of the C++ enum.
    #[qenum(PlaybackModes)]
    enum PlaybackModesShuffleStyle {
        ShuffleRandom,
        ShuffleByAlbum,
        ShuffleWeighted,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay::Rust"]
        #[qproperty(bool, stop_after_current, READ = stop_after_current_value, WRITE = set_stop_after_current, NOTIFY = stop_after_current_changed)]
        #[qproperty(PlaybackModesShuffleStyle, shuffle_style, READ = shuffle_style_value, WRITE = set_shuffle_style, NOTIFY = shuffle_style_changed)]
        #[qproperty(bool, auto_continue, READ = auto_continue_value, WRITE = set_auto_continue, NOTIFY = auto_continue_changed)]
        #[qproperty(i32, repeat_count, READ = repeat_count_value, WRITE = set_repeat_count, NOTIFY = repeat_count_changed)]
        type PlaybackModes = super::PlaybackModesRust;

        #[qsignal]
        fn stop_after_current_changed(self: Pin<&mut PlaybackModes>);
        #[qsignal]
        fn shuffle_style_changed(self: Pin<&mut PlaybackModes>);
        #[qsignal]
        fn auto_continue_changed(self: Pin<&mut PlaybackModes>);
        #[qsignal]
        fn repeat_count_changed(self: Pin<&mut PlaybackModes>);

        fn stop_after_current_value(self: &PlaybackModes) -> bool;
        fn shuffle_style_value(self: &PlaybackModes) -> PlaybackModesShuffleStyle;
        fn auto_continue_value(self: &PlaybackModes) -> bool;
        fn repeat_count_value(self: &PlaybackModes) -> i32;

        fn set_stop_after_current(self: Pin<&mut PlaybackModes>, stop: bool);
        fn set_shuffle_style(self: Pin<&mut PlaybackModes>, style: PlaybackModesShuffleStyle);
        fn set_auto_continue(self: Pin<&mut PlaybackModes>, auto_continue: bool);
        /// The count is limited to the range from 1 to 10.
        fn set_repeat_count(self: Pin<&mut PlaybackModes>, count: i32);

        /// Send the changes to the core, through the forwarder of the playback object.
        fn set_command_forwarder(self: Pin<&mut PlaybackModes>);
    }
}

pub use ffi::PlaybackModes;

/// The state of the object: the values of the play modes. A change also goes to the core as a command, once the sender is set
/// (the playback object sets it at its start).
#[derive(Default)]
pub struct PlaybackModesRust {
    modes: Modes,
    command_sender: Option<Sender<Command>>,
}

impl PlaybackModesRust {
    /// Set the sender of the commands. The playback object calls it through the Rust side; the QML pages never do.
    pub fn set_command_sender(&mut self, sender: Sender<Command>) {
        self.command_sender = Some(sender);
    }

    fn send_command(&self, command: Command) {
        if let Some(sender) = &self.command_sender {
            // A closed receiver means the core is gone. Nothing to do then.
            let _ = sender.send(command);
        }
    }
}

fn to_rules(style: ffi::PlaybackModesShuffleStyle) -> ShuffleStyle {
    match style {
        ffi::PlaybackModesShuffleStyle::ShuffleRandom => ShuffleStyle::Random,
        ffi::PlaybackModesShuffleStyle::ShuffleByAlbum => ShuffleStyle::ByAlbum,
        ffi::PlaybackModesShuffleStyle::ShuffleWeighted => ShuffleStyle::Weighted,
        _ => ShuffleStyle::Random,
    }
}

fn from_rules(style: ShuffleStyle) -> ffi::PlaybackModesShuffleStyle {
    match style {
        ShuffleStyle::Random => ffi::PlaybackModesShuffleStyle::ShuffleRandom,
        ShuffleStyle::ByAlbum => ffi::PlaybackModesShuffleStyle::ShuffleByAlbum,
        ShuffleStyle::Weighted => ffi::PlaybackModesShuffleStyle::ShuffleWeighted,
    }
}

impl PlaybackModes {
    fn stop_after_current_value(&self) -> bool {
        self.rust().modes.stop_after_current()
    }

    fn shuffle_style_value(&self) -> ffi::PlaybackModesShuffleStyle {
        from_rules(self.rust().modes.shuffle_style())
    }

    fn auto_continue_value(&self) -> bool {
        self.rust().modes.auto_continue()
    }

    fn repeat_count_value(&self) -> i32 {
        self.rust().modes.repeat_count()
    }

    fn set_command_forwarder(self: Pin<&mut Self>) {
        CxxQtType::rust_mut(self)
            .get_mut()
            .set_command_sender(crate::playback::command_forwarder());
    }

    fn set_stop_after_current(mut self: Pin<&mut Self>, stop: bool) {
        let state = self.as_mut().rust_mut().get_mut();
        if state.modes.set_stop_after_current(stop) {
            state.send_command(Command::SetStopAfterCurrent(stop));
            self.as_mut().stop_after_current_changed();
        }
    }

    fn set_shuffle_style(mut self: Pin<&mut Self>, style: ffi::PlaybackModesShuffleStyle) {
        let style = to_rules(style);
        let state = self.as_mut().rust_mut().get_mut();
        if state.modes.set_shuffle_style(style) {
            state.send_command(Command::SetShuffleStyle(style));
            self.as_mut().shuffle_style_changed();
        }
    }

    fn set_auto_continue(mut self: Pin<&mut Self>, auto_continue: bool) {
        let state = self.as_mut().rust_mut().get_mut();
        if state.modes.set_auto_continue(auto_continue) {
            state.send_command(Command::SetAutoContinue(auto_continue));
            self.as_mut().auto_continue_changed();
        }
    }

    fn set_repeat_count(mut self: Pin<&mut Self>, count: i32) {
        let state = self.as_mut().rust_mut().get_mut();
        if state.modes.set_repeat_count(count) {
            // The count that the rules keep (the range from 1 to 10) goes to the core.
            state.send_command(Command::SetRepeatCount(state.modes.repeat_count()));
            self.as_mut().repeat_count_changed();
        }
    }
}
