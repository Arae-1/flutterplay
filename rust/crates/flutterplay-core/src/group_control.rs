// SPDX-License-Identifier: GPL-3.0-or-later
//! The bridge between the playback controller of the core and the group. It matches `GroupPlayback` of the C++ code.
//!
//! The actor and the group share one controller. The group calls it from its own tasks, with `&self` methods.
//! The actor also calls it, with the lock. These rules keep the bridge free of deadlocks:
//! - The group delegate never runs inside the controller lock. The controller gets a forwarder. The forwarder only sends a message.
//!   The actor then calls the delegate of the group. No lock is held.
//! - Only the actor reads the events of the controller. It gives the events of the group to `GroupControl::emit`.
//! - Each call that changes the controller wakes the actor. The actor then sends the new events at once.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use flutterplay_group::{
    ControllerEvent as GroupControllerEvent, PlaybackControl, TransportDelegate as GroupDelegate,
};
use flutterplay_playback::{PlaybackController, TransportDelegate as ControllerDelegate};
use flutterplay_queue::RepeatMode;
use flutterplay_types::Song;
use tokio::sync::mpsc;

/// The controller that the actor and the group share.
#[derive(Clone)]
pub(crate) struct SharedController(Arc<Mutex<PlaybackController>>);

impl SharedController {
    pub(crate) fn new(controller: PlaybackController) -> Self {
        Self(Arc::new(Mutex::new(controller)))
    }

    /// Lock the controller. Keep the guard for one statement: a second lock in the same statement is a deadlock.
    pub(crate) fn lock(&self) -> MutexGuard<'_, PlaybackController> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A message from the controller side to the actor.
pub(crate) enum Wake {
    /// The group changed the controller. The actor sends the new events.
    Touched,
}

/// Sends a wake message to the actor.
pub(crate) type Notify = Arc<dyn Fn(Wake) + Send + Sync>;

/// A transport call of the user that the controller gave to the delegate.
#[derive(Debug)]
pub(crate) enum TransportCall {
    Play,
    Pause,
    Next,
    Previous,
    Seek(i64),
    PlayIndex(usize),
    Stop,
    PlaySongs(Vec<Song>, usize),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
}

/// The delegate that the controller sees. It queues the call and wakes the actor.
struct Forwarder {
    pending: Arc<Mutex<VecDeque<TransportCall>>>,
    wake: Notify,
}

impl Forwarder {
    fn forward(&self, call: TransportCall) {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push_back(call);
        (self.wake)(Wake::Touched);
    }
}

impl ControllerDelegate for Forwarder {
    fn play(&self) {
        self.forward(TransportCall::Play);
    }
    fn pause(&self) {
        self.forward(TransportCall::Pause);
    }
    fn next(&self) {
        self.forward(TransportCall::Next);
    }
    fn previous(&self) {
        self.forward(TransportCall::Previous);
    }
    fn seek(&self, position_ms: i64) {
        self.forward(TransportCall::Seek(position_ms));
    }
    fn play_index(&self, row: usize) {
        self.forward(TransportCall::PlayIndex(row));
    }
    fn stop(&self) {
        self.forward(TransportCall::Stop);
    }
    fn play_songs(&self, songs: Vec<Song>, start_row: usize) {
        self.forward(TransportCall::PlaySongs(songs, start_row));
    }
    fn set_shuffle(&self, shuffle: bool) {
        self.forward(TransportCall::SetShuffle(shuffle));
    }
    fn set_repeat(&self, repeat: RepeatMode) {
        self.forward(TransportCall::SetRepeat(repeat));
    }
}

/// What the group sees of the playback controller.
pub(crate) struct GroupControl {
    controller: SharedController,
    wake: Notify,
    pending_transport: Arc<Mutex<VecDeque<TransportCall>>>,
    subscribers: Mutex<Vec<mpsc::UnboundedSender<GroupControllerEvent>>>,
    delegate: Mutex<Option<Arc<dyn GroupDelegate>>>,
}

impl GroupControl {
    pub(crate) fn new(controller: SharedController, wake: Notify) -> Arc<Self> {
        Arc::new(Self {
            controller,
            wake,
            pending_transport: Arc::new(Mutex::new(VecDeque::new())),
            subscribers: Mutex::new(Vec::new()),
            delegate: Mutex::new(None),
        })
    }

    /// Take all queued transport calls in FIFO order.
    pub(crate) fn take_transport_calls(&self) -> Vec<TransportCall> {
        self.pending_transport
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .drain(..)
            .collect()
    }

    /// Give an event of the controller to the group.
    pub(crate) fn emit(&self, event: &GroupControllerEvent) {
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|subscriber| subscriber.send(event.clone()).is_ok());
    }

    /// Run a transport call of the user in the group. It does nothing when no group has installed a delegate.
    pub(crate) fn run_transport(&self, call: TransportCall) {
        let delegate = self
            .delegate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let Some(delegate) = delegate else {
            return;
        };
        match call {
            TransportCall::Play => delegate.play(),
            TransportCall::Pause => delegate.pause(),
            TransportCall::Next => delegate.next(),
            TransportCall::Previous => delegate.previous(),
            TransportCall::Seek(position_ms) => delegate.seek(position_ms),
            TransportCall::PlayIndex(row) => delegate.play_index(row),
            TransportCall::Stop => delegate.stop(),
            TransportCall::PlaySongs(songs, start_row) => delegate.play_songs(songs, start_row),
            TransportCall::SetShuffle(shuffle) => delegate.set_shuffle(shuffle),
            TransportCall::SetRepeat(repeat) => delegate.set_repeat(repeat),
        }
    }

    fn touched(&self) {
        (self.wake)(Wake::Touched);
    }
}

impl PlaybackControl for GroupControl {
    fn local_load_paused(&self) {
        self.controller.lock().local_load_paused();
        self.touched();
    }

    fn local_play(&self) {
        self.controller.lock().local_play();
        self.touched();
    }

    fn local_pause(&self) {
        self.controller.lock().local_pause();
        self.touched();
    }

    fn local_stop(&self) {
        self.controller.lock().local_stop();
        self.touched();
    }

    fn local_seek(&self, position_ms: i64) {
        self.controller.lock().local_seek(position_ms);
        self.touched();
    }

    fn set_sync_speed(&self, speed: f64) {
        self.controller.lock().set_sync_speed(speed);
        self.touched();
    }

    fn audio_pts(&self) -> Option<f64> {
        self.controller.lock().audio_pts()
    }

    fn can_seek_to(&self, position_ms: i64) -> bool {
        self.controller.lock().can_seek_to(position_ms)
    }

    fn reload_start_ms(&self, position_ms: i64) -> Option<i64> {
        self.controller.lock().reload_start_ms(position_ms)
    }

    fn set_muted(&self, muted: bool) {
        self.controller.lock().set_muted(muted);
        self.touched();
    }

    fn is_active(&self) -> bool {
        self.controller.lock().is_active()
    }

    fn is_playing(&self) -> bool {
        self.controller.lock().is_playing()
    }

    fn position_ms(&self) -> i64 {
        self.controller.lock().position_ms()
    }

    fn set_external_sequencing(&self, enabled: bool) {
        self.controller.lock().set_external_sequencing(enabled);
        self.touched();
    }

    fn set_upcoming(&self, song: Option<Song>) {
        self.controller.lock().set_upcoming(song);
        self.touched();
    }

    fn restore(&self, songs: Vec<Song>, current_row: Option<usize>, position_ms: i64) {
        self.controller
            .lock()
            .restore(songs, current_row.unwrap_or(0), position_ms);
        self.touched();
    }

    fn queue_songs(&self) -> Vec<Song> {
        self.controller.lock().queue().songs()
    }

    fn queue_current_index(&self) -> Option<usize> {
        self.controller.lock().queue().current_index()
    }

    fn queue_song_at(&self, row: usize) -> Option<Song> {
        self.controller.lock().queue().song_at(row).cloned()
    }

    fn queue_shuffle(&self) -> bool {
        self.controller.lock().queue().shuffle()
    }

    fn queue_repeat(&self) -> RepeatMode {
        self.controller.lock().queue().repeat()
    }

    fn queue_clear(&self) {
        self.controller
            .lock()
            .mutate_queue(flutterplay_queue::PlayQueue::clear);
        self.touched();
    }

    fn queue_remove_at(&self, row: usize) {
        self.controller.lock().mutate_queue(|queue| {
            queue.remove_at(row);
        });
        self.touched();
    }

    fn queue_append(&self, songs: Vec<Song>) {
        self.controller
            .lock()
            .mutate_queue(|queue| queue.append(songs));
        self.touched();
    }

    fn queue_move(&self, from: usize, to: usize) {
        self.controller.lock().mutate_queue(|queue| {
            queue.move_entry(from, to);
        });
        self.touched();
    }

    fn queue_set_current_index(&self, row: Option<usize>) {
        if let Some(row) = row {
            self.controller.lock().mutate_queue(|queue| {
                queue.set_current_index(row);
            });
            self.touched();
        }
    }

    fn set_transport_delegate(&self, delegate: Option<Arc<dyn GroupDelegate>>) {
        let forwarder: Option<Arc<dyn ControllerDelegate>> = delegate.is_some().then(|| {
            Arc::new(Forwarder {
                pending: Arc::clone(&self.pending_transport),
                wake: Arc::clone(&self.wake),
            }) as Arc<dyn ControllerDelegate>
        });
        *self
            .delegate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = delegate;
        self.controller.lock().set_transport_delegate(forwarder);
    }

    fn subscribe(&self) -> mpsc::UnboundedReceiver<GroupControllerEvent> {
        let (sender, receiver) = mpsc::unbounded_channel();
        self.subscribers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(sender);
        receiver
    }
}
