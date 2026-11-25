//! The view of the playback: the state that the QML pages read, and the commands that they send.
//!
//! The view does not play anything. The core plays the songs and sends `Update::Player` and `Update::StreamInfo`. The view takes these in
//! order and tells Qt what changed. The commands of the QML calls go to the core. A setter that the QML calls keeps the values of the
//! C++ class: a value outside its limits goes to the nearest limit, and a value that does not change sends nothing.

use araeplay_core::{Command, CommandId, PlayerState, Update};
use araeplay_platform::StreamInfo;
use araeplay_queue::RepeatMode;
use araeplay_types::{ItemKind, Song};

use crate::annotations::MarkApplied;
use crate::dispatcher::Delta;
use crate::sent::{SentCommand, ack_cmd, ack_sent, apply_core_value};

/// The volume steps of the keys: one step is 5 percent (`kVolumeStep` of the C++ class).
pub const VOLUME_STEP: i32 = 5;
/// The lowest speed (`kMinSpeed`).
pub const MIN_SPEED: f64 = 0.25;
/// The highest speed (`kMaxSpeed`).
pub const MAX_SPEED: f64 = 4.0;
/// The size of one speed step (`kSpeedStep`).
pub const SPEED_STEP: f64 = 0.05;
/// The longest crossfade in seconds (`kMaxCrossfadeSeconds`).
pub const MAX_CROSSFADE_SECONDS: i32 = 12;

/// One update of the core for the playback view.
#[derive(Debug, Clone, PartialEq)]
pub enum ControllerFeed {
    Player(Box<PlayerState>),
    StreamInfo(StreamInfo),
    /// The core answered a seek. The position of the samples after it is the new one.
    Seeked,
    /// The core finished handling a command.
    CommandDone(CommandId),
}

/// The updates for the playback view, in the order of the core. The merge keeps the order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ControllerDelta(pub Vec<ControllerFeed>);

impl Delta for ControllerDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The filter of the dispatcher: the player, stream, and command-ack updates.
pub fn controller_delta(update: &Update) -> Option<ControllerDelta> {
    match update {
        Update::Player(state) => Some(ControllerDelta(vec![ControllerFeed::Player(Box::new(
            state.clone(),
        ))])),
        Update::Seeked(_) => Some(ControllerDelta(vec![ControllerFeed::Seeked])),
        Update::StreamInfo(info) => Some(ControllerDelta(vec![ControllerFeed::StreamInfo(
            info.clone(),
        )])),
        Update::CommandDone(id) => Some(ControllerDelta(vec![ControllerFeed::CommandDone(*id)])),
        _ => None,
    }
}

/// The values of the view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ControllerState {
    /// The playing state. A play or a pause that the view sets at once stays until the core answers it (see `playing_sent`).
    pub playing: bool,
    /// The playing state of the last update of the core. An update that repeats it does not change `playing`.
    pub core_playing: bool,
    pub loading: bool,
    /// The song. A mark of the user changes it at once (see `apply_mark`).
    pub song: Option<Song>,
    /// The song of the last update of the core. An update that repeats it does not change `song`.
    pub core_song: Option<Song>,
    pub has_next: bool,
    /// The has-next value of the last update of the core. An update that repeats it does not change `has_next`.
    pub core_has_next: bool,
    pub position_ms: i64,
    /// The position of the last update of the core.
    pub core_position_ms: i64,
    pub duration_ms: i64,
    pub stream_info: StreamInfo,
    /// The volume. A volume that the view sets at once stays until the core changes its volume (see `core_volume`).
    pub volume: i32,
    /// The volume of the last update of the core. An update that repeats it does not change `volume`.
    pub core_volume: i32,
    pub crossfade_seconds: i32,
    /// The speed. A speed that the view sets at once stays until the core answers it (see `speed_sent`).
    pub speed: f64,
    /// The speed of the last update of the core.
    pub core_speed: f64,
    /// The pitch correction of the speed.
    pub pitch_correction: bool,
    /// The speed is locked by the group.
    pub speed_locked: bool,
    /// The seeks that the view shows and the core has not answered yet. While non-empty, core position samples do not move
    /// the position back to the samples before the seek.
    pub seeks_sent: Vec<Option<CommandId>>,
    /// The play states that the user set at once and the core has not answered yet, oldest first.
    pub playing_sent: Vec<SentCommand<bool>>,
    /// The volumes that the user set at once and the core has not answered yet, oldest first.
    pub volume_sent: Vec<SentCommand<i32>>,
    /// The speeds that the user set at once and the core has not answered yet, oldest first.
    pub speed_sent: Vec<SentCommand<f64>>,
    /// The song ids (or `None` after clear) that the view set optimistically and the core has not answered yet, oldest first.
    pub songs_sent: Vec<SentCommand<Option<String>>>,
    /// Command id of an optimistic `apply_queue_cleared`, cleared once core answers or acks.
    pub cleared_cmd: Option<CommandId>,
}

/// The Qt side of the view. The Qt object implements it with its signals.
pub trait ControllerHost {
    fn controller_state(&self) -> &ControllerState;
    fn controller_state_mut(&mut self) -> &mut ControllerState;
    fn playing_changed(&mut self);
    fn loading_changed(&mut self);
    fn current_song_changed(&mut self);
    fn current_song_info_changed(&mut self);
    fn has_next_changed(&mut self);
    fn position_changed(&mut self);
    fn duration_changed(&mut self);
    fn stream_info_changed(&mut self);
    fn volume_changed(&mut self);
    fn crossfade_seconds_changed(&mut self);
    fn speed_changed(&mut self);
    fn pitch_correction_changed(&mut self);
    fn speed_locked_changed(&mut self);
}

/// Apply the updates of the core, in their order.
pub fn apply_feeds<H: ControllerHost>(host: &mut H, feeds: Vec<ControllerFeed>) {
    for feed in feeds {
        match feed {
            ControllerFeed::Player(state) => apply_player(host, &state),
            ControllerFeed::StreamInfo(info) => {
                if host.controller_state().stream_info != info {
                    host.controller_state_mut().stream_info = info;
                    host.stream_info_changed();
                }
            }
            ControllerFeed::Seeked => {
                let view = host.controller_state_mut();
                if !view.seeks_sent.is_empty() {
                    view.seeks_sent.remove(0);
                }
            }
            ControllerFeed::CommandDone(id) => apply_command_done(host, id),
        }
    }
}

/// Show a seek at once, as the C++ controller does. The position is clamped like the core does. The core answer ends the wait.
/// Without a song the core answers nothing, so nothing is shown.
pub fn show_seek<H: ControllerHost>(host: &mut H, position_ms: i64, cmd_id: Option<CommandId>) {
    if host.controller_state().song.is_none() {
        return;
    }
    let duration = host.controller_state().duration_ms;
    let position = if duration > 0 {
        position_ms.clamp(0, duration)
    } else {
        position_ms.max(0)
    };
    let view = host.controller_state_mut();
    view.seeks_sent.push(cmd_id);
    if view.position_ms != position {
        view.position_ms = position;
        host.position_changed();
    }
}

/// Apply the player update. Each value that changes sends its signal, in the order of the properties of the C++ class.
fn apply_player<H: ControllerHost>(host: &mut H, state: &PlayerState) {
    let before = host.controller_state().clone();
    {
        let view = host.controller_state_mut();
        apply_core_value(
            &mut view.playing_sent,
            &mut view.playing,
            &mut view.core_playing,
            state.playing,
        );
        view.loading = state.loading;
        // The core sends a bare song (no album, no artist) until it fills it. The view keeps the filled song of the same id.
        if !same_optional_song(&view.core_song, &state.song) {
            let incoming_id = state.song.as_ref().map(|s| s.id.clone());
            let core_id = view.core_song.as_ref().map(|s| s.id.clone());
            if incoming_id != core_id {
                match view
                    .songs_sent
                    .iter()
                    .position(|item| item.value == incoming_id)
                {
                    Some(position) => {
                        view.songs_sent.drain(..=position);
                    }
                    None => {
                        view.songs_sent.clear();
                    }
                }
            }
            if view.songs_sent.is_empty() && !core_bare_over_filled(view, &state.song) {
                view.song = state.song.clone();
                view.cleared_cmd = None;
            }
        } else if let Some(last) = view.songs_sent.last() {
            let incoming_id = state.song.as_ref().map(|s| s.id.clone());
            if last.value == incoming_id {
                view.songs_sent.clear();
            }
        }
        view.core_song = state.song.clone();
        if state.has_next != view.core_has_next {
            view.has_next = state.has_next;
        }
        view.core_has_next = state.has_next;
        view.core_position_ms = state.position_ms;
        // A seek that the view shows keeps its position until the core answers it (see `seeks_sent`).
        if view.seeks_sent.is_empty() {
            view.position_ms = state.position_ms;
        }
        view.duration_ms = state.duration_ms;
        apply_core_value(
            &mut view.volume_sent,
            &mut view.volume,
            &mut view.core_volume,
            state.volume,
        );
        view.crossfade_seconds = state.crossfade_seconds;
        apply_core_value(
            &mut view.speed_sent,
            &mut view.speed,
            &mut view.core_speed,
            state.speed,
        );
        view.pitch_correction = state.pitch_correction;
        view.speed_locked = state.speed_locked;
    }
    emit_player_diff(host, &before);
}

fn apply_command_done<H: ControllerHost>(host: &mut H, done_id: CommandId) {
    let before = host.controller_state().clone();
    {
        let view = host.controller_state_mut();
        ack_sent(
            &mut view.playing_sent,
            &mut view.playing,
            view.core_playing,
            done_id,
        );
        ack_sent(
            &mut view.volume_sent,
            &mut view.volume,
            view.core_volume,
            done_id,
        );
        ack_sent(
            &mut view.speed_sent,
            &mut view.speed,
            view.core_speed,
            done_id,
        );
        let had_seeks = !view.seeks_sent.is_empty();
        view.seeks_sent
            .retain(|id| !id.is_some_and(|id| id <= done_id));
        if had_seeks && view.seeks_sent.is_empty() {
            view.position_ms = view.core_position_ms;
        }
        let had_songs = !view.songs_sent.is_empty();
        view.songs_sent
            .retain(|item| !item.id.is_some_and(|id| id <= done_id));
        let had_cleared = ack_cmd(&mut view.cleared_cmd, done_id);
        if (had_songs && view.songs_sent.is_empty()) || had_cleared {
            if !core_bare_over_filled(view, &view.core_song) {
                view.song = view.core_song.clone();
            }
            if had_cleared {
                view.has_next = view.core_has_next;
            }
        }
    }
    emit_player_diff(host, &before);
}

fn emit_player_diff<H: ControllerHost>(host: &mut H, before: &ControllerState) {
    let after = host.controller_state().clone();
    if before.playing != after.playing {
        host.playing_changed();
    }
    if before.loading != after.loading {
        host.loading_changed();
    }
    if before.song.is_some() != after.song.is_some() {
        host.current_song_changed();
    }
    if !same_shown_song(&before.song, &after.song) {
        host.current_song_info_changed();
    }
    if before.has_next != after.has_next {
        host.has_next_changed();
    }
    if before.position_ms != after.position_ms {
        host.position_changed();
    }
    if before.duration_ms != after.duration_ms {
        host.duration_changed();
    }
    if before.volume != after.volume {
        host.volume_changed();
    }
    if before.crossfade_seconds != after.crossfade_seconds {
        host.crossfade_seconds_changed();
    }
    if before.speed != after.speed {
        host.speed_changed();
    }
    if before.pitch_correction != after.pitch_correction {
        host.pitch_correction_changed();
    }
    if before.speed_locked != after.speed_locked {
        host.speed_locked_changed();
    }
}

/// The queue was cleared at once. The current song and the next song go with it, as the C++ controller has neither without a queue.
/// The core sends the empty song later; it replaces the song only when it changed.
pub fn apply_queue_cleared<H: ControllerHost>(host: &mut H, cmd_id: Option<CommandId>) {
    {
        let view = host.controller_state_mut();
        view.cleared_cmd = cmd_id;
        view.songs_sent.push(SentCommand::new(cmd_id, None));
    }
    // An empty queue has no next song, as the C++ controller computes it from its queue.
    if host.controller_state().has_next {
        host.controller_state_mut().has_next = false;
        host.has_next_changed();
    }
    if host.controller_state().song.is_none() {
        return;
    }
    host.controller_state_mut().song = None;
    host.current_song_changed();
    host.current_song_info_changed();
}

/// The queue offers the song of its current row, at once. The C++ controller reads the song from its queue, so the song shows at
/// the same time as the queue shows it. The core sends the song later; it replaces the song only when it changed.
pub fn apply_offered_song<H: ControllerHost>(
    host: &mut H,
    song: Option<Song>,
    cmd_id: Option<CommandId>,
) {
    if same_optional_song(&host.controller_state().song, &song) {
        if cmd_id.is_none() && same_optional_song(&host.controller_state().core_song, &song) {
            host.controller_state_mut().songs_sent.clear();
        }
        return;
    }
    let was_some = host.controller_state().song.is_some();
    let shown_same = same_shown_song(&host.controller_state().song, &song);
    {
        let view = host.controller_state_mut();
        let song_id = song.as_ref().map(|s| s.id.clone());
        if cmd_id.is_none() && same_optional_song(&view.core_song, &song) {
            view.songs_sent.clear();
        } else {
            view.songs_sent.push(SentCommand::new(cmd_id, song_id));
        }
        view.song = song;
        view.cleared_cmd = None;
    }
    if shown_same {
        return;
    }
    if was_some != host.controller_state().song.is_some() {
        host.current_song_changed();
    }
    host.current_song_info_changed();
}

/// Apply a mark of the user to the current song, at once. The C++ controller has the song in the queue, so it shows the mark at once.
/// The core sends the song with the mark later, and that update replaces the song only when the core changed it.
pub fn apply_mark<H: ControllerHost>(host: &mut H, mark: &MarkApplied) {
    let changed = match host.controller_state_mut().song.as_mut() {
        Some(song) => match mark {
            MarkApplied::Starred {
                kind: ItemKind::Song,
                id,
                starred_at,
            } if *id == song.id => {
                song.starred_at = starred_at.clone();
                true
            }
            MarkApplied::Rating { id, rating } if *id == song.id => {
                song.rating = *rating;
                true
            }
            _ => false,
        },
        None => false,
    };
    if changed {
        host.current_song_info_changed();
    }
}

/// True when the core sends a bare song of the id of the filled song that the view shows. The view keeps the filled song then.
fn core_bare_over_filled(view: &ControllerState, core: &Option<Song>) -> bool {
    match (&view.song, core) {
        (Some(shown), Some(sent)) => sent.is_bare() && !shown.is_bare() && shown.id == sent.id,
        _ => false,
    }
}

/// True when two songs show the same. A song with another star time shows the same when both have the same star state, so a
/// star change shows once: the change of the user, and the core answer with its own star time do not show twice.
fn same_shown_song(left: &Option<Song>, right: &Option<Song>) -> bool {
    match (left, right) {
        (Some(a), Some(b)) if a.starred_at.is_empty() == b.starred_at.is_empty() => {
            let mut a = a.clone();
            let mut b = b.clone();
            a.starred_at.clear();
            b.starred_at.clear();
            same_optional_song(&Some(a), &Some(b))
        }
        _ => same_optional_song(left, right),
    }
}

/// True when two songs hold the same values. The ReplayGain values are NaN for a song that has none, and NaN is not equal to NaN: they
/// compare by their bits, so that a song without ReplayGain does not send the signal again on each update.
fn same_optional_song(left: &Option<Song>, right: &Option<Song>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let mut a = a.clone();
            let mut b = b.clone();
            let gains = |song: &Song| {
                [
                    song.replay_gain_track_gain,
                    song.replay_gain_album_gain,
                    song.replay_gain_track_peak,
                    song.replay_gain_album_peak,
                    song.replay_gain_base_gain,
                    song.replay_gain_fallback_gain,
                ]
            };
            let (ga, gb) = (gains(&a), gains(&b));
            if ga
                .iter()
                .zip(gb.iter())
                .any(|(x, y)| x.to_bits() != y.to_bits())
            {
                return false;
            }
            for song in [&mut a, &mut b] {
                song.replay_gain_track_gain = 0.0;
                song.replay_gain_album_gain = 0.0;
                song.replay_gain_track_peak = 0.0;
                song.replay_gain_album_peak = 0.0;
                song.replay_gain_base_gain = 0.0;
                song.replay_gain_fallback_gain = 0.0;
            }
            a == b
        }
        _ => false,
    }
}

/// The volume that a value gives: the limits are 0 and 100 percent.
pub fn clamp_volume(percent: i32) -> i32 {
    percent.clamp(0, 100)
}

/// The speed that a value gives: the limits, and two decimals (the noise of a slider goes).
pub fn clamp_speed(speed: f64) -> f64 {
    (speed.clamp(MIN_SPEED, MAX_SPEED) * 100.0).round() / 100.0
}

/// The command for a new volume, or nothing when the volume does not change.
pub fn volume_command(current: i32, percent: i32) -> Option<Command> {
    let value = clamp_volume(percent);
    (value != current).then_some(Command::SetVolume(value))
}

/// The command for a step of the volume keys.
pub fn step_volume_command(current: i32, steps: i32) -> Option<Command> {
    volume_command(current, current + steps * VOLUME_STEP)
}

/// The command for a new speed. Nothing happens while the group locks the speed, and nothing when the speed does not change.
pub fn speed_command(current: f64, locked: bool, speed: f64) -> Option<Command> {
    if locked {
        return None;
    }
    let value = clamp_speed(speed);
    (value != current).then_some(Command::SetSpeed(value))
}

/// The command for a step of the speed keys.
pub fn step_speed_command(current: f64, locked: bool, steps: i32) -> Option<Command> {
    speed_command(current, locked, current + f64::from(steps) * SPEED_STEP)
}

/// The command for a new crossfade time. The time stays from 0 to the longest crossfade.
pub fn crossfade_command(current: i32, seconds: i32) -> Option<Command> {
    let value = seconds.clamp(0, MAX_CROSSFADE_SECONDS);
    (value != current).then_some(Command::SetCrossfadeSeconds(value))
}

/// The command for the pitch correction, or nothing when it does not change. While the group locks the speed, nothing happens (as the C++ class).
pub fn pitch_command(current: bool, locked: bool, enabled: bool) -> Option<Command> {
    if locked {
        return None;
    }
    (current != enabled).then_some(Command::SetPitchCorrection(enabled))
}

/// The command for a repeat mode. The mode is set on the queue by the core.
pub fn repeat_command(repeat: RepeatMode) -> Command {
    Command::SetRepeat(repeat)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pitch_change_sends_the_command_only_on_a_change() {
        assert_eq!(
            pitch_command(true, false, false),
            Some(Command::SetPitchCorrection(false))
        );
        assert_eq!(pitch_command(true, false, true), None);
    }

    #[test]
    fn a_locked_speed_does_not_change_the_pitch_correction() {
        assert_eq!(pitch_command(false, true, true), None);
    }

    use super::*;

    /// A host that writes each Qt call to a log.
    #[derive(Default)]
    struct Recorder {
        state: ControllerState,
        log: Vec<&'static str>,
    }

    impl ControllerHost for Recorder {
        fn controller_state(&self) -> &ControllerState {
            &self.state
        }
        fn controller_state_mut(&mut self) -> &mut ControllerState {
            &mut self.state
        }
        fn playing_changed(&mut self) {
            self.log.push("playing");
        }
        fn loading_changed(&mut self) {
            self.log.push("loading");
        }
        fn current_song_changed(&mut self) {
            self.log.push("song");
        }
        fn current_song_info_changed(&mut self) {
            self.log.push("song info");
        }
        fn has_next_changed(&mut self) {
            self.log.push("next");
        }
        fn position_changed(&mut self) {
            self.log.push("position");
        }
        fn duration_changed(&mut self) {
            self.log.push("duration");
        }
        fn stream_info_changed(&mut self) {
            self.log.push("stream");
        }
        fn volume_changed(&mut self) {
            self.log.push("volume");
        }
        fn crossfade_seconds_changed(&mut self) {
            self.log.push("crossfade");
        }
        fn speed_changed(&mut self) {
            self.log.push("speed");
        }
        fn pitch_correction_changed(&mut self) {
            self.log.push("pitch");
        }
        fn speed_locked_changed(&mut self) {
            self.log.push("locked");
        }
    }

    fn song(id: &str) -> Song {
        Song {
            id: id.to_owned(),
            ..Song::default()
        }
    }

    #[test]
    fn a_new_song_sends_the_song_signals_once() {
        let mut host = Recorder::default();
        let state = PlayerState {
            song: Some(song("a")),
            playing: true,
            ..PlayerState::default()
        };
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(state.clone()))],
        );
        assert_eq!(host.log, vec!["playing", "song", "song info"]);
        host.log.clear();
        apply_feeds(&mut host, vec![ControllerFeed::Player(Box::new(state))]);
        assert!(host.log.is_empty());
    }

    #[test]
    fn a_stream_info_sends_its_signal_only_on_a_change() {
        let mut host = Recorder::default();
        let info = StreamInfo {
            codec: "opus".into(),
            ..StreamInfo::default()
        };
        apply_feeds(&mut host, vec![ControllerFeed::StreamInfo(info.clone())]);
        apply_feeds(&mut host, vec![ControllerFeed::StreamInfo(info)]);
        assert_eq!(host.log, vec!["stream"]);
    }

    #[test]
    fn a_steady_core_state_ends_the_sent_play_states_it_matches() {
        // The core never answered "true" and "false" again. Its steady "false" is the newest sent state, so the older
        // "true" cannot arrive any more. A later core change to "true" must show.
        let mut host = Recorder::default();
        host.state.playing_sent = vec![SentCommand::new(None, true), SentCommand::new(None, false)];
        apply_feeds(&mut host, vec![ControllerFeed::Player(Box::default())]);
        assert!(host.state.playing_sent.is_empty());
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                playing: true,
                ..PlayerState::default()
            }))],
        );
        assert!(host.state.playing);
    }

    #[test]
    fn a_steady_core_volume_ends_the_sent_volumes_it_matches() {
        let mut host = Recorder::default();
        host.state.volume = 55;
        host.state.core_volume = 55;
        host.state.volume_sent = vec![SentCommand::new(None, 60), SentCommand::new(None, 55)];
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                volume: 55,
                ..PlayerState::default()
            }))],
        );
        assert!(host.state.volume_sent.is_empty());
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                volume: 60,
                ..PlayerState::default()
            }))],
        );
        assert_eq!(host.state.volume, 60);
    }

    #[test]
    fn command_done_clears_noop_or_rejected_optimistic_states() {
        let mut host = Recorder::default();
        host.state.volume = 50;
        host.state.core_volume = 50;
        host.state.speed = 1.0;
        host.state.core_speed = 1.0;
        host.state.song = Some(song("a"));
        host.state.core_song = Some(song("a"));
        host.state.position_ms = 1_000;
        host.state.core_position_ms = 1_000;

        // Optimistically set playing, volume, speed, seek, and offered song.
        host.state.playing = true;
        host.state
            .playing_sent
            .push(SentCommand::new(Some(CommandId(1)), true));
        host.state.volume = 70;
        host.state
            .volume_sent
            .push(SentCommand::new(Some(CommandId(2)), 70));
        host.state.speed = 1.5;
        host.state
            .speed_sent
            .push(SentCommand::new(Some(CommandId(3)), 1.5));
        show_seek(&mut host, 5_000, Some(CommandId(4)));
        apply_offered_song(&mut host, Some(song("b")), Some(CommandId(5)));
        host.log.clear();

        // Core rejects/ignores all 5 commands without emitting Player/Seeked deltas.
        apply_feeds(&mut host, vec![ControllerFeed::CommandDone(CommandId(5))]);

        assert!(host.state.playing_sent.is_empty());
        assert!(!host.state.playing);
        assert!(host.state.volume_sent.is_empty());
        assert_eq!(host.state.volume, 50);
        assert!(host.state.speed_sent.is_empty());
        assert_eq!(host.state.speed, 1.0);
        assert!(host.state.seeks_sent.is_empty());
        assert_eq!(host.state.position_ms, 1_000);
        assert_eq!(host.state.song.as_ref().map(|s| s.id.as_str()), Some("a"));
        assert!(host.log.contains(&"playing"));
        assert!(host.log.contains(&"volume"));
        assert!(host.log.contains(&"speed"));
        assert!(host.log.contains(&"position"));
        assert!(host.log.contains(&"song info"));
    }

    #[test]
    fn the_volume_stays_in_range() {
        assert_eq!(clamp_volume(-5), 0);
        assert_eq!(clamp_volume(101), 100);
        assert_eq!(volume_command(50, 150), Some(Command::SetVolume(100)));
        assert_eq!(volume_command(100, 120), None);
        assert_eq!(step_volume_command(98, 1), Some(Command::SetVolume(100)));
        assert_eq!(step_volume_command(3, -1), Some(Command::SetVolume(0)));
    }

    #[test]
    fn the_speed_stays_in_range_with_two_decimals() {
        assert_eq!(clamp_speed(0.1), 0.25);
        assert_eq!(clamp_speed(9.0), 4.0);
        assert_eq!(clamp_speed(1.234), 1.23);
        assert_eq!(speed_command(1.0, false, 2.0), Some(Command::SetSpeed(2.0)));
        assert_eq!(speed_command(1.0, false, 1.0), None);
    }

    #[test]
    fn a_locked_speed_does_not_change() {
        assert_eq!(speed_command(1.0, true, 2.0), None);
        assert_eq!(step_speed_command(1.0, true, 1), None);
    }

    #[test]
    fn a_speed_step_is_five_hundredths() {
        assert_eq!(
            step_speed_command(1.0, false, 1),
            Some(Command::SetSpeed(1.05))
        );
        assert_eq!(
            step_speed_command(1.0, false, -1),
            Some(Command::SetSpeed(0.95))
        );
    }

    #[test]
    fn the_crossfade_stays_in_range() {
        assert_eq!(
            crossfade_command(0, 20),
            Some(Command::SetCrossfadeSeconds(12))
        );
        assert_eq!(crossfade_command(12, 12), None);
        assert_eq!(
            crossfade_command(3, -2),
            Some(Command::SetCrossfadeSeconds(0))
        );
    }

    #[test]
    fn a_position_change_sends_only_its_signal() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                position_ms: 4_000,
                ..PlayerState::default()
            }))],
        );
        assert_eq!(host.log, vec!["position"]);
    }

    #[test]
    fn rapid_offered_songs_keep_latest_across_intermediate_updates_and_reconcile() {
        let mut host = Recorder::default();
        host.state.song = Some(song("a"));
        host.state.core_song = Some(song("a"));

        apply_offered_song(&mut host, Some(song("b")), Some(CommandId(1)));
        apply_offered_song(&mut host, Some(song("c")), Some(CommandId(2)));
        assert_eq!(host.state.song.as_ref().map(|s| s.id.as_str()), Some("c"));

        // Intermediate update from cmd 1 ("b") must not overwrite optimistic "c".
        apply_feeds(
            &mut host,
            vec![
                ControllerFeed::Player(Box::new(PlayerState {
                    song: Some(song("b")),
                    ..PlayerState::default()
                })),
                ControllerFeed::CommandDone(CommandId(1)),
            ],
        );
        assert_eq!(host.state.song.as_ref().map(|s| s.id.as_str()), Some("c"));
        assert_eq!(host.state.songs_sent.len(), 1);

        // If cmd 2 is rejected/no-op, CommandDone(2) reconciles to core_song ("b").
        apply_feeds(&mut host, vec![ControllerFeed::CommandDone(CommandId(2))]);
        assert!(host.state.songs_sent.is_empty());
        assert_eq!(host.state.song.as_ref().map(|s| s.id.as_str()), Some("b"));
    }

    #[test]
    fn rapid_speed_steps_keep_latest_across_intermediate_updates_and_reconcile() {
        let mut host = Recorder::default();
        host.state.speed = 1.0;
        host.state.core_speed = 1.0;

        host.state.speed = 1.05;
        host.state
            .speed_sent
            .push(SentCommand::new(Some(CommandId(1)), 1.05));
        host.state.speed = 1.1;
        host.state
            .speed_sent
            .push(SentCommand::new(Some(CommandId(2)), 1.1));

        // Intermediate update from cmd 1 (1.05) keeps optimistic 1.10.
        apply_feeds(
            &mut host,
            vec![
                ControllerFeed::Player(Box::new(PlayerState {
                    speed: 1.05,
                    ..PlayerState::default()
                })),
                ControllerFeed::CommandDone(CommandId(1)),
            ],
        );
        assert_eq!(host.state.speed, 1.1);
        assert_eq!(host.state.speed_sent.len(), 1);

        // Core locks speed and rejects cmd 2: CommandDone(2) reconciles back to 1.05.
        apply_feeds(
            &mut host,
            vec![
                ControllerFeed::Player(Box::new(PlayerState {
                    speed: 1.05,
                    speed_locked: true,
                    ..PlayerState::default()
                })),
                ControllerFeed::CommandDone(CommandId(2)),
            ],
        );
        assert!(host.state.speed_sent.is_empty());
        assert_eq!(host.state.speed, 1.05);
        assert!(host.state.speed_locked);
    }

    #[test]
    fn a_view_seek_holds_against_a_core_snapshot_sent_before_the_seek() {
        let mut host = Recorder::default();
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                song: Some(song("a")),
                duration_ms: 180_000,
                position_ms: 10_000,
                ..PlayerState::default()
            }))],
        );
        show_seek(&mut host, 60_000, Some(CommandId(4)));
        // A snapshot of the core that was made before the seek arrives after the seek is shown.
        apply_feeds(
            &mut host,
            vec![ControllerFeed::Player(Box::new(PlayerState {
                song: Some(song("a")),
                duration_ms: 180_000,
                position_ms: 10_100,
                ..PlayerState::default()
            }))],
        );
        assert_eq!(host.state.position_ms, 60_000);
    }
}
