//! `PlaybackModes`, the play modes of the queue that are not the shuffle switch and not the repeat mode. It is the Rust port of the C++
//! class `PlaybackModes` (`src/core/queue/playbackmodes.h`).
//!
//! The object only holds values. The rules (the clamp of the repeat count, the signal on a change) are in `flutterplay_queue::PlaybackModes`.
//! The object sends a signal only when a value changes, as the C++ setters do.
//!
//! NAMES. The C++ class `PlaybackModes` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! The enum is `PlaybackModesShuffleStyle` (a Rust enum name must be unique in C++). QML sees the bare name `ShuffleStyle` through the
//! shim `PlaybackModesEnums` (`src/ui/shim/enums.h`).

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use flutterplay_core::{Command, CommandId};
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::playback_modes::{ModesFeed, ModesState, modes_delta};
use flutterplay_queue::ShuffleStyle;

use crate::playback::CommandSender;
use crate::qt_support::dispatcher::subscribe;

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
        #[namespace = "Flutterplay::Rust"]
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
        /// Take the updates of the core: the values follow the player state. Call it once, when the object is made.
        fn follow_updates(self: Pin<&mut PlaybackModes>);
    }

    impl cxx_qt::Threading for PlaybackModes {}
}

pub use ffi::PlaybackModes;

/// The state of the object: the values of the play modes. A change also goes to the core as a command, once the sender is set
/// (the playback object sets it at its start).
#[derive(Default)]
pub struct PlaybackModesRust {
    state: ModesState,
    command_sender: Option<CommandSender>,
    registration: Option<Registration>,
}

impl PlaybackModesRust {
    /// Set the sender of the commands. The playback object calls it through the Rust side; the QML pages never do.
    pub(crate) fn set_command_sender(&mut self, sender: CommandSender) {
        self.command_sender = Some(sender);
    }

    fn send_command(&self, command: Command) -> Option<CommandId> {
        self.command_sender
            .as_ref()
            .and_then(|sender| sender.send(command))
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
        self.rust().state.modes.stop_after_current()
    }

    fn shuffle_style_value(&self) -> ffi::PlaybackModesShuffleStyle {
        from_rules(self.rust().state.modes.shuffle_style())
    }

    fn auto_continue_value(&self) -> bool {
        self.rust().state.modes.auto_continue()
    }

    fn repeat_count_value(&self) -> i32 {
        self.rust().state.modes.repeat_count()
    }

    fn set_command_forwarder(self: Pin<&mut Self>) {
        CxxQtType::rust_mut(self)
            .get_mut()
            .set_command_sender(crate::playback::core_command_sender());
    }

    fn follow_updates(mut self: Pin<&mut Self>) {
        if self.rust().registration.is_some() {
            return;
        }
        let thread = self.qt_thread();
        let registration = subscribe(thread, modes_delta, |object, delta| {
            object.apply_updates(delta.0);
        });
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }

    /// Set the values of the core. The setters send no command, and a value that does not change sends no signal.
    fn apply_updates(mut self: Pin<&mut Self>, feeds: Vec<ModesFeed>) {
        let changed = self.as_mut().rust_mut().get_mut().state.apply_feeds(feeds);
        if changed.stop_after_current {
            self.as_mut().stop_after_current_changed();
        }
        if changed.shuffle_style {
            self.as_mut().shuffle_style_changed();
        }
        if changed.auto_continue {
            self.as_mut().auto_continue_changed();
        }
        if changed.repeat_count {
            self.as_mut().repeat_count_changed();
        }
    }

    fn set_stop_after_current(mut self: Pin<&mut Self>, stop: bool) {
        if self.rust().state.modes.stop_after_current() == stop {
            return;
        }
        let id = self.rust().send_command(Command::SetStopAfterCurrent(stop));
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .state
            .set_stop_after_current(stop, id)
        {
            self.as_mut().stop_after_current_changed();
        }
    }

    fn set_shuffle_style(mut self: Pin<&mut Self>, style: ffi::PlaybackModesShuffleStyle) {
        let style = to_rules(style);
        if self.rust().state.modes.shuffle_style() == style {
            return;
        }
        let id = self.rust().send_command(Command::SetShuffleStyle(style));
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .state
            .set_shuffle_style(style, id)
        {
            self.as_mut().shuffle_style_changed();
        }
    }

    fn set_auto_continue(mut self: Pin<&mut Self>, auto_continue: bool) {
        if self.rust().state.modes.auto_continue() == auto_continue {
            return;
        }
        let id = self
            .rust()
            .send_command(Command::SetAutoContinue(auto_continue));
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .state
            .set_auto_continue(auto_continue, id)
        {
            self.as_mut().auto_continue_changed();
        }
    }

    fn set_repeat_count(mut self: Pin<&mut Self>, count: i32) {
        let clamped = {
            let mut probe = self.rust().state.modes;
            if !probe.set_repeat_count(count) {
                return;
            }
            probe.repeat_count()
        };
        let id = self.rust().send_command(Command::SetRepeatCount(clamped));
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .state
            .set_repeat_count(count, id)
        {
            self.as_mut().repeat_count_changed();
        }
    }
}
