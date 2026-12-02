// The variants of the repeat mode of the bridge are built by C++ (the QML calls), so the Rust build sees them as never built.
#![allow(dead_code)]

//! `PlaybackController`, the view of the playback as the QML pages see it. It is the Rust port of the C++ class `PlaybackController`
//! (`src/core/player/playbackcontroller.h`), for the members that QML uses. The rules are in `flutterplay_desktop_logic::playback_controller`.
//!
//! The members that QML does not use stay out of the Rust object. They are listed in `PlaybackController.rust-omit.json` with their reasons.
//!
//! The view takes the updates of the core (`Update::Player`, `Update::StreamInfo`) through the dispatcher once `follow_updates` ran. The
//! calls of the QML pages send commands to the core through the command sender. The values change only when the update comes back.
//!
//! NAMES. The C++ class `PlaybackController` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use flutterplay_core::{Command, CommandId};
use flutterplay_desktop_logic::annotations::MarkApplied;
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::playback_controller::{
    ControllerDelta, ControllerHost, ControllerState, MAX_SPEED, MIN_SPEED, SPEED_STEP,
    apply_feeds, apply_mark, apply_offered_song, apply_queue_cleared, controller_delta,
    crossfade_command, pitch_command, repeat_command, show_seek, speed_command, step_speed_command,
    step_volume_command, volume_command,
};
use flutterplay_desktop_logic::sent::SentCommand;
use flutterplay_queue::RepeatMode;

use flutterplay_desktop_logic::fields::FieldValue;

use crate::group_playback::GroupPlayback;
use crate::library_model::song_gadget;
use crate::play_queue_model::PlayQueueModel;
use crate::playback::CommandSender;
use crate::qt_support::cleared::{self, ClearRegistration};
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::marks::{self, MarkRegistration};
use crate::qt_support::variant::{VariantMap, field_variant};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        // The C++ parameter of `seek` is qint64. The metatype of i64 is std::int64_t, which QML and the test helpers do not match.
        include!("cxx-qt-lib/qtypes.h");
        type qint64 = cxx_qt_lib::qint64;
    }

    /// The repeat modes of the queue, as the controller takes them from QML.
    #[qenum(PlaybackController)]
    enum PlaybackControllerRepeatMode {
        RepeatOff,
        RepeatAll,
        RepeatOne,
    }

    // The maker of the StreamInfo gadget (src/ui/shim/records.cpp).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/records.h");
        #[rust_name = "stream_info_gadget"]
        fn recordStreamInfo(fields: &QMap_QString_QVariant) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, playing, READ = playing_value, NOTIFY = playing_changed)]
        #[qproperty(bool, loading, READ = loading_value, NOTIFY = loading_changed)]
        #[qproperty(bool, has_song, READ = has_song_value, NOTIFY = current_song_changed)]
        #[qproperty(bool, has_next, READ = has_next_value, NOTIFY = has_next_changed)]
        #[qproperty(QVariant, current_song, READ = current_song_value, NOTIFY = current_song_info_changed)]
        #[qproperty(i64, position_ms, READ = position_value, NOTIFY = position_changed)]
        #[qproperty(i64, duration_ms, READ = duration_value, NOTIFY = duration_changed)]
        #[qproperty(QVariant, stream_info, READ = stream_info_value, NOTIFY = stream_info_changed)]
        #[qproperty(i32, volume, READ = volume_value, WRITE = set_volume, NOTIFY = volume_changed)]
        #[qproperty(i32, crossfade_seconds, READ = crossfade_seconds_value, WRITE = set_crossfade_seconds, NOTIFY = crossfade_seconds_changed)]
        #[qproperty(f64, speed, READ = speed_value, WRITE = set_speed, NOTIFY = speed_changed)]
        #[qproperty(bool, pitch_correction, READ = pitch_correction_value, WRITE = set_pitch_correction, NOTIFY = pitch_correction_changed)]
        #[qproperty(bool, speed_locked, READ = speed_locked_value, NOTIFY = speed_locked_changed)]
        #[qproperty(f64, min_speed, READ = min_speed_value, CONSTANT)]
        #[qproperty(f64, max_speed, READ = max_speed_value, CONSTANT)]
        #[qproperty(f64, speed_step, READ = speed_step_value, CONSTANT)]
        type PlaybackController = super::PlaybackControllerRust;

        #[qsignal]
        fn playing_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn current_song_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn current_song_info_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn has_next_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn position_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn duration_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn stream_info_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn volume_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn crossfade_seconds_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn speed_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn pitch_correction_changed(self: Pin<&mut PlaybackController>);
        #[qsignal]
        fn speed_locked_changed(self: Pin<&mut PlaybackController>);

        fn playing_value(self: &PlaybackController) -> bool;
        fn loading_value(self: &PlaybackController) -> bool;
        fn has_song_value(self: &PlaybackController) -> bool;
        fn has_next_value(self: &PlaybackController) -> bool;
        fn current_song_value(self: &PlaybackController) -> QVariant;
        fn position_value(self: &PlaybackController) -> i64;
        fn duration_value(self: &PlaybackController) -> i64;
        fn stream_info_value(self: &PlaybackController) -> QVariant;
        fn volume_value(self: &PlaybackController) -> i32;
        fn crossfade_seconds_value(self: &PlaybackController) -> i32;
        fn speed_value(self: &PlaybackController) -> f64;
        fn pitch_correction_value(self: &PlaybackController) -> bool;
        fn speed_locked_value(self: &PlaybackController) -> bool;
        fn min_speed_value(self: &PlaybackController) -> f64;
        fn max_speed_value(self: &PlaybackController) -> f64;
        fn speed_step_value(self: &PlaybackController) -> f64;

        fn set_volume(self: Pin<&mut PlaybackController>, percent: i32);
        fn set_crossfade_seconds(self: Pin<&mut PlaybackController>, seconds: i32);
        fn set_speed(self: Pin<&mut PlaybackController>, speed: f64);
        fn set_pitch_correction(self: Pin<&mut PlaybackController>, enabled: bool);

        /// Take the updates of the core from now on. A second call does nothing.
        fn follow_updates(self: Pin<&mut PlaybackController>);
        /// Send the commands of the calls to the core, through the forwarder of the playback object.
        fn set_command_forwarder(self: Pin<&mut PlaybackController>);
        /// Test only: the commands of the calls go to a list that `playback_commands` reads. The product never calls it.
        fn record_commands(self: Pin<&mut PlaybackController>);

        #[qinvokable]
        fn play(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn pause(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn toggle_play_pause(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn stop(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn next(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn previous(self: Pin<&mut PlaybackController>);
        #[qinvokable]
        fn play_index(self: Pin<&mut PlaybackController>, row: i32);
        #[qinvokable]
        fn seek(self: Pin<&mut PlaybackController>, position_ms: qint64);
        #[qinvokable]
        fn set_repeat(self: Pin<&mut PlaybackController>, repeat: PlaybackControllerRepeatMode);
        #[qinvokable]
        fn set_shuffle(self: Pin<&mut PlaybackController>, shuffle: bool);
        #[qinvokable]
        fn step_speed(self: Pin<&mut PlaybackController>, steps: i32);
        #[qinvokable]
        fn step_volume(self: Pin<&mut PlaybackController>, steps: i32);
    }

    impl cxx_qt::Threading for PlaybackController {}
}

pub use ffi::PlaybackController;

/// The state of the view. The values start as the C++ class starts.
pub struct PlaybackControllerRust {
    state: ControllerState,
    command_sender: Option<CommandSender>,
    registration: Option<Registration>,
    /// The marks of the user (stars and ratings) apply to the current song at once. It exists once `follow_updates` ran.
    marks: Option<MarkRegistration>,
    /// The clears of the queue: the current song goes at once. It exists once `follow_updates` ran.
    cleared: Option<ClearRegistration>,
    /// The queue of the playback object. The controller shows the repeat mode and the shuffle switch on it at once. Null until it
    /// is linked.
    queue: *mut PlayQueueModel,
    /// The group of the playback object. The controller checks whether it may apply seeks at once. Null until it is linked.
    group: *mut GroupPlayback,
}

impl Default for PlaybackControllerRust {
    fn default() -> Self {
        Self {
            state: ControllerState {
                volume: 100,
                core_volume: 100,
                speed: 1.0,
                core_speed: 1.0,
                pitch_correction: true,
                ..ControllerState::default()
            },
            command_sender: None,
            registration: None,
            marks: None,
            cleared: None,
            queue: std::ptr::null_mut(),
            group: std::ptr::null_mut(),
        }
    }
}

impl PlaybackControllerRust {
    /// The cover key of the song that the controller shows. None without a song or without a cover key.
    pub(crate) fn current_cover_key(&self) -> Option<String> {
        self.state
            .song
            .as_ref()
            .map(|song| song.cover_art_key().to_owned())
            .filter(|key| !key.is_empty())
    }

    /// Set the sender of the commands. The playback object calls it through the Rust side; the QML pages never do.
    pub(crate) fn set_command_sender(&mut self, sender: CommandSender) {
        self.command_sender = Some(sender);
    }
}

/// The Qt calls of the view, through the Pin of the object (the same pattern as the other list views).
pub struct ControllerRows<'a>(pub Pin<&'a mut PlaybackController>);

impl ControllerHost for ControllerRows<'_> {
    fn controller_state(&self) -> &ControllerState {
        &CxxQtType::rust(&*self.0).state
    }

    fn controller_state_mut(&mut self) -> &mut ControllerState {
        &mut CxxQtType::rust_mut(self.0.as_mut()).get_mut().state
    }

    fn playing_changed(&mut self) {
        self.0.as_mut().playing_changed();
    }

    fn loading_changed(&mut self) {
        self.0.as_mut().loading_changed();
    }

    fn current_song_changed(&mut self) {
        self.0.as_mut().current_song_changed();
    }

    fn current_song_info_changed(&mut self) {
        self.0.as_mut().current_song_info_changed();
    }

    fn has_next_changed(&mut self) {
        self.0.as_mut().has_next_changed();
    }

    fn position_changed(&mut self) {
        self.0.as_mut().position_changed();
    }

    fn duration_changed(&mut self) {
        self.0.as_mut().duration_changed();
    }

    fn stream_info_changed(&mut self) {
        self.0.as_mut().stream_info_changed();
    }

    fn volume_changed(&mut self) {
        self.0.as_mut().volume_changed();
    }

    fn crossfade_seconds_changed(&mut self) {
        self.0.as_mut().crossfade_seconds_changed();
    }

    fn speed_changed(&mut self) {
        self.0.as_mut().speed_changed();
    }

    fn pitch_correction_changed(&mut self) {
        self.0.as_mut().pitch_correction_changed();
    }

    fn speed_locked_changed(&mut self) {
        self.0.as_mut().speed_locked_changed();
    }
}

fn to_queue_mode(repeat: ffi::PlaybackControllerRepeatMode) -> RepeatMode {
    match repeat {
        ffi::PlaybackControllerRepeatMode::RepeatOff => RepeatMode::Off,
        ffi::PlaybackControllerRepeatMode::RepeatAll => RepeatMode::All,
        // The generated enum has the values RepeatOff, RepeatAll and RepeatOne only; RepeatOne is the fallback.
        _ => RepeatMode::One,
    }
}

/// The stream information as a StreamInfo gadget in a QVariant.
fn stream_info_variant(info: &flutterplay_platform::StreamInfo) -> QVariant {
    let mut map = VariantMap::default();
    map.insert(
        QString::from("codec"),
        field_variant(FieldValue::Text(&info.codec)),
    );
    map.insert(
        QString::from("bitRate"),
        field_variant(FieldValue::Int(info.bit_rate)),
    );
    map.insert(
        QString::from("sampleRate"),
        field_variant(FieldValue::Int(info.sample_rate)),
    );
    map.insert(
        QString::from("channels"),
        field_variant(FieldValue::Int(info.channels)),
    );
    ffi::stream_info_gadget(&map)
}

impl PlaybackController {
    fn playing_value(&self) -> bool {
        self.rust().state.playing
    }

    fn loading_value(&self) -> bool {
        self.rust().state.loading
    }

    fn has_song_value(&self) -> bool {
        self.rust().state.song.is_some()
    }

    fn has_next_value(&self) -> bool {
        self.rust().state.has_next
    }

    /// An empty Song when the queue is empty, as the C++ property gives it.
    fn current_song_value(&self) -> QVariant {
        match &self.rust().state.song {
            Some(song) => song_gadget(song),
            None => song_gadget(&flutterplay_types::Song::default()),
        }
    }

    fn position_value(&self) -> i64 {
        self.rust().state.position_ms
    }

    fn duration_value(&self) -> i64 {
        self.rust().state.duration_ms
    }

    fn stream_info_value(&self) -> QVariant {
        stream_info_variant(&self.rust().state.stream_info)
    }

    fn volume_value(&self) -> i32 {
        self.rust().state.volume
    }

    fn crossfade_seconds_value(&self) -> i32 {
        self.rust().state.crossfade_seconds
    }

    fn speed_value(&self) -> f64 {
        self.rust().state.speed
    }

    fn pitch_correction_value(&self) -> bool {
        self.rust().state.pitch_correction
    }

    fn speed_locked_value(&self) -> bool {
        self.rust().state.speed_locked
    }

    fn min_speed_value(&self) -> f64 {
        MIN_SPEED
    }

    fn max_speed_value(&self) -> f64 {
        MAX_SPEED
    }

    fn speed_step_value(&self) -> f64 {
        SPEED_STEP
    }

    fn send_command(&self, command: Option<Command>) -> Option<CommandId> {
        if let (Some(command), Some(sender)) = (command, &self.rust().command_sender) {
            // A closed receiver means the core is gone. Nothing to do then.
            return sender.send(command);
        }
        None
    }

    fn set_volume(self: Pin<&mut Self>, percent: i32) {
        let current = self.rust().state.volume;
        self.send_volume_command(volume_command(current, percent));
    }

    /// Send a volume command. The new volume shows at once, as the C++ controller shows it. The core answer keeps it.
    fn send_volume_command(mut self: Pin<&mut Self>, command: Option<Command>) {
        if let Some(Command::SetVolume(volume)) = command {
            let id = self.send_command(Some(Command::SetVolume(volume)));
            let state = &mut self.as_mut().rust_mut().get_mut().state;
            state.volume = volume;
            state.volume_sent.push(SentCommand::new(id, volume));
            self.as_mut().volume_changed();
        }
    }

    fn set_crossfade_seconds(self: Pin<&mut Self>, seconds: i32) {
        let current = self.rust().state.crossfade_seconds;
        self.send_command(crossfade_command(current, seconds));
    }

    fn set_speed(self: Pin<&mut Self>, speed: f64) {
        let state = &self.rust().state;
        let command = speed_command(state.speed, state.speed_locked, speed);
        self.send_speed_command(command);
    }

    /// Send a speed command. The new speed shows at once, as the C++ controller shows it, so a second key press in the same
    /// moment starts from it. The core confirms the speed later, and its update gives the same value.
    fn send_speed_command(mut self: Pin<&mut Self>, command: Option<Command>) {
        if let Some(Command::SetSpeed(speed)) = command {
            let id = self.send_command(Some(Command::SetSpeed(speed)));
            let state = &mut self.as_mut().rust_mut().get_mut().state;
            state.speed = speed;
            state.speed_sent.push(SentCommand::new(id, speed));
            self.as_mut().speed_changed();
        }
    }

    /// The pitch correction of the user. The core applies it and sends the new state.
    fn set_pitch_correction(self: Pin<&mut Self>, enabled: bool) {
        let state = &self.rust().state;
        let command = pitch_command(state.pitch_correction, state.speed_locked, enabled);
        self.send_command(command);
    }

    fn set_command_forwarder(self: Pin<&mut Self>) {
        CxxQtType::rust_mut(self)
            .get_mut()
            .set_command_sender(crate::playback::core_command_sender());
    }

    pub(crate) fn follow_updates(mut self: Pin<&mut Self>) {
        if self.rust().registration.is_some() {
            return;
        }
        let thread = self.qt_thread();
        let registration = subscribe(
            thread,
            controller_delta,
            |object, delta: ControllerDelta| {
                apply_feeds(&mut ControllerRows(object), delta.0);
            },
        );
        let marks_thread = self.qt_thread();
        let marks = marks::subscribe(move |mark| {
            let mark = mark.clone();
            let _ = marks_thread.queue(move |object| object.apply_mark(mark));
        });
        let cleared_thread = self.qt_thread();
        let cleared = cleared::subscribe(move |cmd_id| {
            let _ = cleared_thread.queue(move |object| object.apply_queue_cleared(cmd_id));
        });
        let state = CxxQtType::rust_mut(self.as_mut()).get_mut();
        state.registration = Some(registration);
        state.marks = Some(marks);
        state.cleared = Some(cleared);
    }

    /// Apply a mark of the user to the current song. Runs on the thread of the object.
    fn apply_mark(self: Pin<&mut Self>, mark: MarkApplied) {
        apply_mark(&mut ControllerRows(self), &mark);
    }

    /// Drop the current song after a clear of the queue. Runs on the thread of the object.
    fn apply_queue_cleared(self: Pin<&mut Self>, cmd_id: Option<CommandId>) {
        apply_queue_cleared(&mut ControllerRows(self), cmd_id);
    }

    #[cfg_attr(not(any(test, feature = "test-hooks")), allow(unused_mut))]
    fn record_commands(mut self: Pin<&mut Self>) {
        #[cfg(any(test, feature = "test-hooks"))]
        {
            let (sender, receiver) = std::sync::mpsc::channel();
            CxxQtType::rust_mut(self.as_mut()).get_mut().command_sender =
                Some(crate::playback::CommandSender::Recorder(sender));
            *crate::testing::recorded_commands_receiver()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(receiver);
        }
        #[cfg(not(any(test, feature = "test-hooks")))]
        {
            let _ = self;
        }
    }

    fn play(mut self: Pin<&mut Self>) {
        let id = self.send_command(Some(Command::Resume));
        if self.rust().state.song.is_some() {
            self.as_mut().show_playing(true, id);
        }
    }

    fn pause(mut self: Pin<&mut Self>) {
        let id = self.send_command(Some(Command::Pause));
        self.as_mut().show_playing(false, id);
    }

    pub(crate) fn toggle_play_pause(mut self: Pin<&mut Self>) {
        let id = self.send_command(Some(Command::TogglePlayPause));
        if self.rust().state.playing {
            self.as_mut().show_playing(false, id);
        } else if self.rust().state.song.is_some() {
            self.as_mut().show_playing(true, id);
        }
    }

    /// Show the playing state at once, as the C++ controller does. The core answer that the user does not expect corrects it (see `playing_sent`).
    fn show_playing(mut self: Pin<&mut Self>, playing: bool, id: Option<CommandId>) {
        if self.rust().state.playing != playing {
            let state = &mut self.as_mut().rust_mut().get_mut().state;
            state.playing = playing;
            state.playing_sent.push(SentCommand::new(id, playing));
            self.as_mut().playing_changed();
        }
    }

    pub(crate) fn stop(self: Pin<&mut Self>) {
        self.send_command(Some(Command::Stop));
    }

    pub(crate) fn next(mut self: Pin<&mut Self>) {
        let id = self.send_command(Some(Command::Next));
        self.as_mut().show_step(true, id);
    }

    pub(crate) fn previous(mut self: Pin<&mut Self>) {
        let id = self.send_command(Some(Command::Previous));
        self.as_mut().show_step(false, id);
    }

    /// Move the queue to the next or previous row at once, as the C++ controller does. The core answer corrects it if needed.
    fn show_step(self: Pin<&mut Self>, forward: bool, cmd_id: Option<CommandId>) {
        let queue = self.rust().queue;
        if !queue.is_null() {
            // SAFETY: as in `set_repeat`.
            let queue = unsafe { Pin::new_unchecked(&mut *queue) };
            queue.show_step(forward, cmd_id);
        }
    }

    fn play_index(self: Pin<&mut Self>, row: i32) {
        if let Ok(row) = usize::try_from(row) {
            self.send_command(Some(Command::PlayIndex(row)));
        }
    }

    fn seek(mut self: Pin<&mut Self>, position_ms: cxx_qt_lib::qint64) {
        let position_ms = i64::from(position_ms);
        let id = self.send_command(Some(Command::Seek { position_ms }));
        // The position moves at once, as the C++ controller does. The core answer ends the wait (see `show_seek`).
        if self.controls_at_once() {
            let mut host = ControllerRows(self.as_mut());
            show_seek(&mut host, position_ms, id);
        }
    }

    fn set_repeat(self: Pin<&mut Self>, repeat: ffi::PlaybackControllerRepeatMode) {
        let repeat = to_queue_mode(repeat);
        let id = self.send_command(Some(repeat_command(repeat)));
        // The queue shows the mode at once: the C++ controller sets it on its queue the same way.
        let queue = self.rust().queue;
        if !queue.is_null() {
            // SAFETY: the playback object links the queue and the controller, and both live as long as it does. The queue is not
            // borrowed here.
            let queue = unsafe { Pin::new_unchecked(&mut *queue) };
            queue.show_repeat_mode(repeat, id);
        }
    }

    fn set_shuffle(self: Pin<&mut Self>, shuffle: bool) {
        let id = self.send_command(Some(Command::SetShuffle(shuffle)));
        let queue = self.rust().queue;
        if !queue.is_null() {
            // SAFETY: as in `set_repeat`.
            let queue = unsafe { Pin::new_unchecked(&mut *queue) };
            queue.show_shuffle_mode(shuffle, id);
        }
    }

    /// The queue offers the song of its current row, or none. The controller shows it at once, as the C++ controller reads it from
    /// the queue.
    pub(crate) fn offer_current_song(
        self: Pin<&mut Self>,
        song: Option<flutterplay_types::Song>,
        cmd_id: Option<CommandId>,
    ) {
        apply_offered_song(&mut ControllerRows(self), song, cmd_id);
    }

    /// Link the queue of the playback object. Called once, before the first update.
    pub(crate) unsafe fn set_queue(mut self: Pin<&mut Self>, queue: *mut PlayQueueModel) {
        self.as_mut().rust_mut().get_mut().queue = queue;
    }

    /// Link the group of the playback object. Called once, before the first update.
    ///
    /// # Safety
    /// `group` must be null or point at a live `GroupPlayback` until this object is destroyed.
    pub(crate) unsafe fn set_group(mut self: Pin<&mut Self>, group: *mut GroupPlayback) {
        self.as_mut().rust_mut().get_mut().group = group;
    }

    fn controls_at_once(&self) -> bool {
        let group = self.rust().group;
        if group.is_null() {
            return true;
        }
        // SAFETY: the playback object links the group and this controller, and both live as long as the playback object.
        unsafe { (&*group).controls_at_once() }
    }

    pub(crate) fn step_speed(self: Pin<&mut Self>, steps: i32) {
        let state = &self.rust().state;
        let command = step_speed_command(state.speed, state.speed_locked, steps);
        self.send_speed_command(command);
    }

    pub(crate) fn step_volume(self: Pin<&mut Self>, steps: i32) {
        let current = self.rust().state.volume;
        self.send_volume_command(step_volume_command(current, steps));
    }
}
