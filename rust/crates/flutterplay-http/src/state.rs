// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared API state snapshot and WebSocket event types.

use flutterplay_core::{
    DownloadsState, EqualizerState, Notice, OfflineState, PlayOrderEntry, PlayerState,
    ReplayGainSettings, ScrobbleState, SessionState, SleepTimerMode, SleepTimerState, Update,
};
use flutterplay_platform::StreamInfo;
use flutterplay_queue::QueueEntry;
use serde::Serialize;

use crate::dto::{
    DownloadsStateDto, EqualizerStateDto, NoticeDto, OfflineStateDto, PlayOrderEntryDto,
    PlayerStateDto, QueueEntryDto, ReplayGainSettingsDto, ScrobbleStateDto, SessionStateDto,
    SleepTimerStateDto, SongDto, StreamInfoDto,
};

/// Current snapshot of all player, session, queue, and audio state.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiSnapshot {
    pub session: SessionState,
    pub player: PlayerState,
    pub stream_info: StreamInfo,
    pub queue: Vec<QueueEntry>,
    pub queue_order: Vec<u64>,
    pub play_order: Vec<PlayOrderEntry>,
    pub equalizer: EqualizerState,
    pub replay_gain: ReplayGainSettings,
    pub sleep_timer: SleepTimerState,
    pub scrobble: ScrobbleState,
    pub offline: OfflineState,
    pub downloads: DownloadsState,
}

impl Default for ApiSnapshot {
    fn default() -> Self {
        Self {
            session: SessionState::default(),
            player: PlayerState::default(),
            stream_info: StreamInfo::default(),
            queue: Vec::new(),
            queue_order: Vec::new(),
            play_order: Vec::new(),
            equalizer: EqualizerState::default(),
            replay_gain: ReplayGainSettings::default(),
            sleep_timer: SleepTimerState {
                mode: SleepTimerMode::Off,
                remaining_seconds: 0,
                fading: false,
                last_minutes: 0,
                time_available: false,
                end_available: false,
            },
            scrobble: ScrobbleState::default(),
            offline: OfflineState::default(),
            downloads: DownloadsState::default(),
        }
    }
}

/// JSON-serializable view of [`ApiSnapshot`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ApiSnapshotDto {
    pub session: SessionStateDto,
    pub player: PlayerStateDto,
    pub stream_info: StreamInfoDto,
    pub queue: Vec<QueueEntryDto>,
    pub queue_order: Vec<u64>,
    pub play_order: Vec<PlayOrderEntryDto>,
    pub equalizer: EqualizerStateDto,
    pub replay_gain: ReplayGainSettingsDto,
    pub sleep_timer: SleepTimerStateDto,
    pub scrobble: ScrobbleStateDto,
    pub offline: OfflineStateDto,
    pub downloads: DownloadsStateDto,
}

impl From<&ApiSnapshot> for ApiSnapshotDto {
    fn from(s: &ApiSnapshot) -> Self {
        Self {
            session: SessionStateDto::from(&s.session),
            player: PlayerStateDto::from(&s.player),
            stream_info: StreamInfoDto::from(&s.stream_info),
            queue: s.queue.iter().map(QueueEntryDto::from).collect(),
            queue_order: s.queue_order.clone(),
            play_order: s.play_order.iter().map(PlayOrderEntryDto::from).collect(),
            equalizer: EqualizerStateDto::from(&s.equalizer),
            replay_gain: ReplayGainSettingsDto::from(&s.replay_gain),
            sleep_timer: SleepTimerStateDto::from(&s.sleep_timer),
            scrobble: ScrobbleStateDto::from(&s.scrobble),
            offline: OfflineStateDto::from(&s.offline),
            downloads: DownloadsStateDto::from(&s.downloads),
        }
    }
}

/// Queue payload broadcast over WebSocket after a queue diff is applied.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WsQueuePayload {
    pub entries: Vec<QueueEntryDto>,
}

/// Library revision payload broadcast over WebSocket.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct WsLibraryChangedPayload {
    pub revision: u64,
}

/// Seek position payload broadcast over WebSocket.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct WsSeekedPayload {
    pub position_ms: i64,
}

/// Event pushed to connected WebSocket clients.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum WsEvent {
    Snapshot(Box<ApiSnapshotDto>),
    Session(Box<SessionStateDto>),
    Player(Box<PlayerStateDto>),
    PlayBegan(Box<SongDto>),
    PlayEnded,
    Seeked(WsSeekedPayload),
    StreamInfo(StreamInfoDto),
    Queue(WsQueuePayload),
    QueueOrder(Vec<u64>),
    PlayOrder(Vec<PlayOrderEntryDto>),
    Equalizer(EqualizerStateDto),
    ReplayGain(ReplayGainSettingsDto),
    SleepTimer(SleepTimerStateDto),
    SleepTimerFinished,
    Scrobble(Box<ScrobbleStateDto>),
    Offline(OfflineStateDto),
    Downloads(Box<DownloadsStateDto>),
    LibraryChanged(WsLibraryChangedPayload),
    Notice(NoticeDto),
}

impl ApiSnapshot {
    /// Apply a core [`Update`] to the snapshot and return the corresponding [`WsEvent`], if any.
    pub fn apply_update(&mut self, update: &Update) -> Option<WsEvent> {
        match update {
            Update::Session(state) => {
                self.session = state.clone();
                Some(WsEvent::Session(Box::new(SessionStateDto::from(state))))
            }
            Update::Player(state) => {
                self.player = state.clone();
                Some(WsEvent::Player(Box::new(PlayerStateDto::from(state))))
            }
            Update::PlayBegan(song) => Some(WsEvent::PlayBegan(Box::new(SongDto::from(song)))),
            Update::PlayEnded => Some(WsEvent::PlayEnded),
            Update::Seeked(position_ms) => Some(WsEvent::Seeked(WsSeekedPayload {
                position_ms: *position_ms,
            })),
            Update::StreamInfo(info) => {
                self.stream_info = info.clone();
                Some(WsEvent::StreamInfo(StreamInfoDto::from(info)))
            }
            Update::Queue(diff) => {
                diff.clone().apply(&mut self.queue);
                Some(WsEvent::Queue(WsQueuePayload {
                    entries: self.queue.iter().map(QueueEntryDto::from).collect(),
                }))
            }
            Update::QueueOrder(order) => {
                self.queue_order = order.clone();
                Some(WsEvent::QueueOrder(order.clone()))
            }
            Update::PlayOrder(order) => {
                self.play_order = order.clone();
                Some(WsEvent::PlayOrder(
                    order.iter().map(PlayOrderEntryDto::from).collect(),
                ))
            }
            Update::Equalizer(eq) => {
                self.equalizer = eq.clone();
                Some(WsEvent::Equalizer(EqualizerStateDto::from(eq)))
            }
            Update::ReplayGain(rg) => {
                self.replay_gain = *rg;
                Some(WsEvent::ReplayGain(ReplayGainSettingsDto::from(rg)))
            }
            Update::SleepTimer(timer) => {
                self.sleep_timer = *timer;
                Some(WsEvent::SleepTimer(SleepTimerStateDto::from(timer)))
            }
            Update::SleepTimerFinished => Some(WsEvent::SleepTimerFinished),
            Update::Scrobble(scrobble) => {
                self.scrobble = scrobble.clone();
                Some(WsEvent::Scrobble(Box::new(ScrobbleStateDto::from(
                    scrobble,
                ))))
            }
            Update::Offline(offline) => {
                self.offline = *offline;
                Some(WsEvent::Offline(OfflineStateDto::from(offline)))
            }
            Update::Downloads(downloads) => {
                self.downloads = downloads.clone();
                Some(WsEvent::Downloads(Box::new(DownloadsStateDto::from(
                    downloads,
                ))))
            }
            Update::LibraryChanged { revision } => {
                Some(WsEvent::LibraryChanged(WsLibraryChangedPayload {
                    revision: *revision,
                }))
            }
            Update::Notice(notice) => Some(WsEvent::Notice(NoticeDto::from(notice))),
            _ => None,
        }
    }

    /// Build a [`WsEvent::Snapshot`] from the current state.
    pub fn to_ws_snapshot(&self) -> WsEvent {
        WsEvent::Snapshot(Box::new(ApiSnapshotDto::from(self)))
    }
}

/// Convert a [`Notice`] into its JSON DTO.
#[allow(dead_code)]
pub(crate) fn notice_dto(notice: &Notice) -> NoticeDto {
    NoticeDto::from(notice)
}
