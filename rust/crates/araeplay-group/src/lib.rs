// SPDX-License-Identifier: GPL-3.0-or-later
//! Group playback sessions, encrypted WebSocket transport, transport links, and group playback.

pub mod controller_sync_player;
pub mod group_playback;
pub mod group_session_host;
pub mod group_session_member;
pub mod guest_transport;
pub mod host_transport;
pub mod log;
pub mod session_messages;
pub mod session_state;
pub mod session_transport_link;
pub mod sync_transport_link;

pub use controller_sync_player::{
    AudioPlayerController, CanSeekHook, ControllerEvent, ControllerSyncPlayer, PlaybackControl,
    ReloadStartHook, StreamUrlProvider, TransportDelegate, UpcomingHook,
};
pub use group_playback::{
    GroupPlayback, GroupPlaybackConfig, GroupPlaybackEvent, GroupPlaybackRole, SongCheck,
    SongChecker, SongResolver,
};
pub use group_session_host::{
    GroupSessionHost, GroupSessionHostConfig, HostSender, HostSessionEvent, SongSampler,
};
pub use group_session_member::{GroupSessionMember, MemberSender, MemberSessionEvent};
pub use guest_transport::{
    GroupGuestTransport, GuestTransportConfig, GuestTransportError, GuestTransportEvent,
    GuestTransportInitError, GuestTransportState,
};
pub use host_transport::{
    GroupHostTransport, HostTransportConfig, HostTransportError, HostTransportEvent, MemberId,
};
pub use session_messages::*;
pub use session_state::*;
pub use session_transport_link::{SessionHostLink, SessionMemberLink};
pub use sync_transport_link::{StateHandler, SyncGuestLink, SyncHostLink, sync_wire};
