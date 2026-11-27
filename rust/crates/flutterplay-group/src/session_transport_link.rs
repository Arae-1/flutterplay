// SPDX-License-Identifier: GPL-3.0-or-later
//! Links between session state machines and transports (`sessiontransportlink.*`).

use std::sync::{Arc, Mutex};

use flutterplay_group_sync::Clock;
use flutterplay_group_wire::frames::MessageType;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::group_session_host::{
    GroupSessionHost, GroupSessionHostConfig, HostSender, HostSessionEvent,
};
use crate::group_session_member::{GroupSessionMember, MemberSender, MemberSessionEvent};
use crate::guest_transport::{GroupGuestTransport, GuestTransportEvent};
use crate::host_transport::{GroupHostTransport, HostTransportEvent};

struct TransportHostSender {
    transport: GroupHostTransport,
}

impl HostSender for TransportHostSender {
    fn send(&self, member: u32, msg_type: u8, payload: Vec<u8>) {
        self.transport.send(member, msg_type, &payload);
    }
}

struct TransportMemberSender {
    transport: GroupGuestTransport,
}

impl MemberSender for TransportMemberSender {
    fn send(&self, msg_type: u8, payload: Vec<u8>) -> bool {
        self.transport.send(msg_type, &payload)
    }
}

type HostEventCallback = Arc<dyn Fn(&[HostSessionEvent]) + Send + Sync>;
type MemberEventCallback = Arc<dyn Fn(&[MemberSessionEvent]) + Send + Sync>;

/// Connects [`GroupSessionHost`] to [`GroupHostTransport`].
pub struct SessionHostLink<C: Clock + Send + Sync + 'static> {
    session: Arc<Mutex<GroupSessionHost<C>>>,
    subscribers: Arc<Mutex<Vec<mpsc::UnboundedSender<HostSessionEvent>>>>,
    callback: Arc<Mutex<Option<HostEventCallback>>>,
    task: JoinHandle<()>,
}

impl<C: Clock + Send + Sync + 'static> SessionHostLink<C> {
    pub fn new(transport: GroupHostTransport, config: GroupSessionHostConfig<C>) -> Self {
        Self::with_runtime(transport, config, Handle::current())
    }

    pub fn with_runtime(
        transport: GroupHostTransport,
        config: GroupSessionHostConfig<C>,
        runtime: Handle,
    ) -> Self {
        let sender = Arc::new(TransportHostSender {
            transport: transport.clone(),
        });
        let session = Arc::new(Mutex::new(GroupSessionHost::new(sender, config)));
        let subscribers: Arc<Mutex<Vec<mpsc::UnboundedSender<HostSessionEvent>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let callback: Arc<Mutex<Option<HostEventCallback>>> = Arc::new(Mutex::new(None));

        let mut rx = transport.subscribe();
        let session_ref = Arc::clone(&session);
        let subs_ref = Arc::clone(&subscribers);
        let cb_ref = Arc::clone(&callback);

        let task = runtime.spawn(async move {
            while let Some(event) = rx.recv().await {
                let emitted = match event {
                    HostTransportEvent::MessageReceived {
                        member,
                        msg_type,
                        payload,
                    } if MessageType::is_control_type(msg_type) => {
                        let mut guard = session_ref.lock().unwrap_or_else(|e| e.into_inner());
                        guard.handle_message(member, msg_type, &payload);
                        guard.take_events()
                    }
                    HostTransportEvent::MemberLeft(member) => {
                        let mut guard = session_ref.lock().unwrap_or_else(|e| e.into_inner());
                        guard.member_disconnected(member);
                        guard.take_events()
                    }
                    _ => continue,
                };
                dispatch_host_events(&subs_ref, &cb_ref, &emitted);
            }
        });

        Self {
            session,
            subscribers,
            callback,
            task,
        }
    }

    pub fn session(&self) -> &Arc<Mutex<GroupSessionHost<C>>> {
        &self.session
    }

    /// Subscribe to session events.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<HostSessionEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        guard.push(tx);
        rx
    }

    /// Set a synchronous callback for session events delivered over the transport task.
    pub fn set_event_callback(&self, cb: Option<HostEventCallback>) {
        let mut guard = self.callback.lock().unwrap_or_else(|e| e.into_inner());
        *guard = cb;
    }

    /// Run `f` on the locked session and emit any resulting events to subscribers.
    pub fn update<R>(&self, f: impl FnOnce(&mut GroupSessionHost<C>) -> R) -> R {
        let (result, events) = {
            let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
            let result = f(&mut guard);
            let events = guard.take_events();
            (result, events)
        };
        dispatch_host_events(&self.subscribers, &self.callback, &events);
        result
    }

    /// Run `f` on the locked session without invoking the synchronous callback.
    pub fn with_session<R>(&self, f: impl FnOnce(&GroupSessionHost<C>) -> R) -> R {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    pub fn close(&self) {
        self.task.abort();
    }
}

impl<C: Clock + Send + Sync + 'static> Drop for SessionHostLink<C> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn dispatch_host_events(
    subscribers: &Arc<Mutex<Vec<mpsc::UnboundedSender<HostSessionEvent>>>>,
    callback: &Arc<Mutex<Option<HostEventCallback>>>,
    events: &[HostSessionEvent],
) {
    if events.is_empty() {
        return;
    }
    let cb = {
        let guard = callback.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    if let Some(cb) = cb {
        cb(events);
    }
    let mut subs = subscribers.lock().unwrap_or_else(|e| e.into_inner());
    for event in events {
        subs.retain(|tx| tx.send(event.clone()).is_ok());
    }
}

/// Connects [`GroupSessionMember`] to [`GroupGuestTransport`].
pub struct SessionMemberLink {
    session: Arc<Mutex<GroupSessionMember>>,
    subscribers: Arc<Mutex<Vec<mpsc::UnboundedSender<MemberSessionEvent>>>>,
    callback: Arc<Mutex<Option<MemberEventCallback>>>,
    task: JoinHandle<()>,
}

impl SessionMemberLink {
    pub fn new(transport: GroupGuestTransport, wanted_name: &str) -> Self {
        Self::with_runtime(transport, wanted_name, Handle::current())
    }

    pub fn with_runtime(
        transport: GroupGuestTransport,
        wanted_name: &str,
        runtime: Handle,
    ) -> Self {
        let sender = Arc::new(TransportMemberSender {
            transport: transport.clone(),
        });
        let session = Arc::new(Mutex::new(GroupSessionMember::new(sender, wanted_name)));
        let subscribers: Arc<Mutex<Vec<mpsc::UnboundedSender<MemberSessionEvent>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let callback: Arc<Mutex<Option<MemberEventCallback>>> = Arc::new(Mutex::new(None));

        let mut rx = transport.subscribe();
        let session_ref = Arc::clone(&session);
        let subs_ref = Arc::clone(&subscribers);
        let cb_ref = Arc::clone(&callback);

        let task = runtime.spawn(async move {
            while let Some(event) = rx.recv().await {
                let emitted = match event {
                    GuestTransportEvent::Connected => {
                        let guard = session_ref.lock().unwrap_or_else(|e| e.into_inner());
                        guard.start();
                        continue;
                    }
                    GuestTransportEvent::MessageReceived { msg_type, payload }
                        if MessageType::is_control_type(msg_type) =>
                    {
                        let mut guard = session_ref.lock().unwrap_or_else(|e| e.into_inner());
                        guard.handle_message(msg_type, &payload);
                        guard.take_events()
                    }
                    _ => continue,
                };
                dispatch_member_events(&subs_ref, &cb_ref, &emitted);
            }
        });

        Self {
            session,
            subscribers,
            callback,
            task,
        }
    }

    pub fn session(&self) -> &Arc<Mutex<GroupSessionMember>> {
        &self.session
    }

    /// Subscribe to session events.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<MemberSessionEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        guard.push(tx);
        rx
    }

    /// Set a synchronous callback for session events delivered over the transport task.
    pub fn set_event_callback(&self, cb: Option<MemberEventCallback>) {
        let mut guard = self.callback.lock().unwrap_or_else(|e| e.into_inner());
        *guard = cb;
    }

    pub fn with_session<R>(&self, f: impl FnOnce(&GroupSessionMember) -> R) -> R {
        let guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    pub fn update<R>(&self, f: impl FnOnce(&mut GroupSessionMember) -> R) -> R {
        let (result, events) = {
            let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
            let result = f(&mut guard);
            let events = guard.take_events();
            (result, events)
        };
        dispatch_member_events(&self.subscribers, &self.callback, &events);
        result
    }

    pub fn close(&self) {
        self.task.abort();
    }
}

impl Drop for SessionMemberLink {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn dispatch_member_events(
    subscribers: &Arc<Mutex<Vec<mpsc::UnboundedSender<MemberSessionEvent>>>>,
    callback: &Arc<Mutex<Option<MemberEventCallback>>>,
    events: &[MemberSessionEvent],
) {
    if events.is_empty() {
        return;
    }
    let cb = {
        let guard = callback.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    if let Some(cb) = cb {
        cb(events);
    }
    let mut subs = subscribers.lock().unwrap_or_else(|e| e.into_inner());
    for event in events {
        subs.retain(|tx| tx.send(event.clone()).is_ok());
    }
}
