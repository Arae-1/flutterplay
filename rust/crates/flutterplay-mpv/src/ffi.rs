// SPDX-License-Identifier: GPL-3.0-or-later
//! The only module of the crate with `unsafe` code: the safe layer over the libmpv client API.
//!
//! Rules of this module:
//! - Every `unsafe` block has a `SAFETY` comment.
//! - The functions copy all data that mpv owns into Rust values before they return.
//!   No pointer of mpv leaves this module.
//! - [`Handle`] owns one `mpv_handle`.
//!   Its `Drop` removes the wakeup callback before mpv destroys the handle.
//!
//! The libmpv client API is thread-safe. So [`Handle`] is `Send`.
//! It is not `Sync`, because only one thread at a time may wait for events of one handle (see `mpv_wait_event` in `client.h`).

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::ptr::NonNull;

use libmpv2_sys as sys;

/// An error code of mpv. A code below `0` is an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpvError(pub i32);

impl MpvError {
    /// The error code `MPV_ERROR_INVALID_PARAMETER`.
    pub const INVALID_PARAMETER: Self = Self(sys::mpv_error_MPV_ERROR_INVALID_PARAMETER);

    /// Return the text that mpv gives for the code.
    pub fn message(self) -> String {
        error_string(self.0)
    }
}

impl fmt::Display for MpvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for MpvError {}

/// Return the text that mpv gives for an error code.
pub fn error_string(code: i32) -> String {
    // SAFETY: mpv_error_string accepts any code and returns a pointer to a static string.
    unsafe { CStr::from_ptr(sys::mpv_error_string(code)) }
        .to_string_lossy()
        .into_owned()
}

/// Return the version of the libmpv client API that the program uses at run time.
///
/// The high 16 bits are the major version. The low 16 bits are the minor version.
pub fn client_api_version() -> u64 {
    // SAFETY: the function takes no argument and has no side effect.
    // The type is `c_ulong`, which is 64 bits wide on the 64-bit Linux targets of the desktop app.
    unsafe { sys::mpv_client_api_version() }
}

/// Return the reading of the clock `CLOCK_MONOTONIC_RAW` in nanoseconds.
///
/// This is the clock that the group code uses for its time base.
pub fn monotonic_raw_ns() -> i64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid timespec that lives for the call.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &raw mut time) };
    if status != 0 {
        return 0;
    }
    // `time_t` and the nanoseconds are 64 bits wide on the 64-bit Linux targets of the desktop app.
    time.tv_sec * 1_000_000_000 + time.tv_nsec
}

/// A value tree of mpv (`mpv_node`), copied into Rust values.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    None,
    String(String),
    Flag(bool),
    Int(i64),
    Double(f64),
    Array(Vec<Node>),
    /// The entries of a map in the order of mpv.
    Map(Vec<(String, Node)>),
}

/// The value of an observed property.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    /// The property has no value now, or the format is not one that the wrapper reads.
    None,
    Flag(bool),
    Double(f64),
}

/// The reason in the event `MPV_EVENT_END_FILE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndFileReason {
    EndOfFile,
    Stopped,
    Error,
    Redirect,
}

/// The kind of a reply to an asynchronous request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    Command,
    SetProperty,
}

/// An event of mpv, copied into Rust values. Events that the wrapper does not use are `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    StartFile,
    FileLoaded,
    EndFile {
        reason: EndFileReason,
        error: i32,
    },
    PlaybackRestart,
    PropertyChange {
        name: String,
        value: PropertyValue,
    },
    /// The reply to `command_async` or to `set_property_*_async`.
    Reply {
        kind: ReplyKind,
        userdata: u64,
        error: i32,
    },
    /// The reply to `get_property_node_async`. `value` is `None` when the request failed or the
    /// reply has no value.
    GetPropertyReply {
        userdata: u64,
        error: i32,
        value: Option<Node>,
    },
    LogMessage {
        prefix: String,
        text: String,
    },
    Other,
}

/// The format of an observed property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserveFormat {
    Flag,
    Double,
}

type WakeupCallback = Box<dyn Fn() + Send + Sync>;

/// The function that mpv calls when it has new events.
///
/// # Safety
///
/// `data` shall be the pointer to a live `WakeupCallback` that `Handle::set_wakeup` made.
unsafe extern "C" fn wakeup_trampoline(data: *mut c_void) {
    // SAFETY: the caller gives the pointer of `Handle::set_wakeup`. `Handle` keeps the callback alive
    // until it removed the trampoline from mpv. mpv calls this function with a lock that
    // `mpv_set_wakeup_callback` also takes, so no call runs after the removal.
    let callback = unsafe { &*data.cast::<WakeupCallback>() };
    callback();
}

/// One `mpv_handle`.
pub struct Handle {
    raw: NonNull<sys::mpv_handle>,
    /// The callback that the trampoline calls. It is a leaked box, which `Drop` and
    /// `set_wakeup` free after they removed the callback from mpv.
    wakeup: Option<NonNull<WakeupCallback>>,
}

// SAFETY: the libmpv client API is thread-safe. So the handle can move to another thread.
// The field `wakeup` is only used by `&mut self` functions and by `Drop`.
// `Handle` is not `Sync`. libmpv allows only one thread at a time in `mpv_wait_event` for one handle.
unsafe impl Send for Handle {}

fn c_string(text: &str) -> Result<CString, MpvError> {
    CString::new(text).map_err(|_| MpvError::INVALID_PARAMETER)
}

fn check(status: c_int) -> Result<(), MpvError> {
    if status < 0 {
        Err(MpvError(status))
    } else {
        Ok(())
    }
}

impl Handle {
    /// Create a handle that is not initialized. Return `None` when mpv cannot create it.
    pub fn create() -> Option<Self> {
        // SAFETY: mpv_create takes no argument. It returns a new handle or null.
        let raw = NonNull::new(unsafe { sys::mpv_create() })?;
        Some(Self { raw, wakeup: None })
    }

    /// Set an option as text. This works before `initialize` and for some options after it.
    pub fn set_option(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let name = c_string(name)?;
        let value = c_string(value)?;
        // SAFETY: the handle is live and both pointers are valid C strings for the call.
        check(unsafe {
            sys::mpv_set_option_string(self.raw.as_ptr(), name.as_ptr(), value.as_ptr())
        })
    }

    /// Initialize the player core.
    pub fn initialize(&self) -> Result<(), MpvError> {
        // SAFETY: the handle is live.
        check(unsafe { sys::mpv_initialize(self.raw.as_ptr()) })
    }

    /// Ask mpv for the log messages of a level and the levels above it.
    pub fn request_log_messages(&self, level: &str) {
        if let Ok(level) = c_string(level) {
            // SAFETY: the handle is live and `level` is a valid C string for the call.
            unsafe { sys::mpv_request_log_messages(self.raw.as_ptr(), level.as_ptr()) };
        }
    }

    /// Observe a property. The events of this observation have the id `userdata`.
    pub fn observe_property(&self, userdata: u64, name: &str, format: ObserveFormat) {
        let Ok(name) = c_string(name) else {
            return;
        };
        let format = match format {
            ObserveFormat::Flag => sys::mpv_format_MPV_FORMAT_FLAG,
            ObserveFormat::Double => sys::mpv_format_MPV_FORMAT_DOUBLE,
        };
        // SAFETY: the handle is live and `name` is a valid C string for the call.
        unsafe { sys::mpv_observe_property(self.raw.as_ptr(), userdata, name.as_ptr(), format) };
    }

    /// Remove all observations with the id `userdata`.
    pub fn unobserve_property(&self, userdata: u64) {
        // SAFETY: the handle is live.
        unsafe { sys::mpv_unobserve_property(self.raw.as_ptr(), userdata) };
    }

    /// Send a command. The reply comes as an event with the id `userdata`.
    pub fn command_async(&self, userdata: u64, arguments: &[&str]) -> Result<(), MpvError> {
        let owned = arguments
            .iter()
            .map(|argument| c_string(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let mut argv: Vec<*const c_char> = owned.iter().map(|argument| argument.as_ptr()).collect();
        argv.push(std::ptr::null());
        // SAFETY: the handle is live. `argv` ends with a null pointer and all other pointers refer
        // to C strings in `owned`, which live for the call. mpv copies the arguments.
        check(unsafe { sys::mpv_command_async(self.raw.as_ptr(), userdata, argv.as_mut_ptr()) })
    }

    /// Set a flag property without waiting. The reply comes as an event.
    pub fn set_flag_async(&self, userdata: u64, name: &str, value: bool) -> Result<(), MpvError> {
        let name = c_string(name)?;
        let mut flag = c_int::from(value);
        // SAFETY: the handle is live. `flag` is an int for the format FLAG. mpv copies the value.
        check(unsafe {
            sys::mpv_set_property_async(
                self.raw.as_ptr(),
                userdata,
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_FLAG,
                (&raw mut flag).cast::<c_void>(),
            )
        })
    }

    /// Set a double property without waiting. The reply comes as an event.
    pub fn set_double_async(&self, userdata: u64, name: &str, value: f64) -> Result<(), MpvError> {
        let name = c_string(name)?;
        let mut number = value;
        // SAFETY: the handle is live. `number` is a double for the format DOUBLE. mpv copies the value.
        check(unsafe {
            sys::mpv_set_property_async(
                self.raw.as_ptr(),
                userdata,
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_DOUBLE,
                (&raw mut number).cast::<c_void>(),
            )
        })
    }

    /// Ask for a property as a node without waiting. The reply is the event `GetPropertyReply`.
    pub fn get_node_async(&self, userdata: u64, name: &str) -> Result<(), MpvError> {
        let name = c_string(name)?;
        // SAFETY: the handle is live and `name` is a valid C string for the call.
        check(unsafe {
            sys::mpv_get_property_async(
                self.raw.as_ptr(),
                userdata,
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_NODE,
            )
        })
    }

    /// Read a flag property. This waits for mpv.
    pub fn get_flag(&self, name: &str) -> Option<bool> {
        let name = c_string(name).ok()?;
        let mut flag: c_int = 0;
        // SAFETY: the handle is live. `flag` is an int for the format FLAG.
        let status = unsafe {
            sys::mpv_get_property(
                self.raw.as_ptr(),
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_FLAG,
                (&raw mut flag).cast::<c_void>(),
            )
        };
        (status >= 0).then_some(flag != 0)
    }

    /// Read a double property. This waits for mpv.
    pub fn get_double(&self, name: &str) -> Option<f64> {
        let name = c_string(name).ok()?;
        let mut number = 0.0_f64;
        // SAFETY: the handle is live. `number` is a double for the format DOUBLE.
        let status = unsafe {
            sys::mpv_get_property(
                self.raw.as_ptr(),
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_DOUBLE,
                (&raw mut number).cast::<c_void>(),
            )
        };
        (status >= 0).then_some(number)
    }

    /// Read an integer property. This waits for mpv.
    pub fn get_int(&self, name: &str) -> Option<i64> {
        let name = c_string(name).ok()?;
        let mut number = 0_i64;
        // SAFETY: the handle is live. `number` is an int64 for the format INT64.
        let status = unsafe {
            sys::mpv_get_property(
                self.raw.as_ptr(),
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_INT64,
                (&raw mut number).cast::<c_void>(),
            )
        };
        (status >= 0).then_some(number)
    }

    /// Read a property as text. This waits for mpv.
    pub fn get_string(&self, name: &str) -> Option<String> {
        let name = c_string(name).ok()?;
        // SAFETY: the handle is live and `name` is a valid C string for the call.
        let raw = unsafe { sys::mpv_get_property_string(self.raw.as_ptr(), name.as_ptr()) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: mpv returned a valid C string. We copy it and free it with mpv_free as the
        // documentation of mpv_get_property_string requires.
        let text = unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: `raw` came from mpv_get_property_string and nobody uses it after this call.
        unsafe { sys::mpv_free(raw.cast::<c_void>()) };
        Some(text)
    }

    /// Read a property as a node tree. This waits for mpv.
    pub fn get_node(&self, name: &str) -> Option<Node> {
        let name = c_string(name).ok()?;
        // SAFETY: an all-zero mpv_node is the valid value with the format NONE.
        let mut node: sys::mpv_node = unsafe { std::mem::zeroed() };
        // SAFETY: the handle is live. `node` is an mpv_node for the format NODE.
        let status = unsafe {
            sys::mpv_get_property(
                self.raw.as_ptr(),
                name.as_ptr(),
                sys::mpv_format_MPV_FORMAT_NODE,
                (&raw mut node).cast::<c_void>(),
            )
        };
        if status < 0 {
            return None;
        }
        // SAFETY: mpv filled `node`. We copy the tree and then free it with mpv_free_node_contents.
        let value = unsafe { read_node(&raw const node) };
        // SAFETY: `node` was filled by mpv_get_property and nobody uses it after this call.
        unsafe { sys::mpv_free_node_contents(&raw mut node) };
        Some(value)
    }

    /// Take the next event without waiting. Return `None` when the queue is empty.
    pub fn next_event(&self) -> Option<Event> {
        // SAFETY: the handle is live. The call with the time 0 never waits. The event stays valid
        // until the next call of mpv_wait_event, and this function copies it before it returns.
        let event = unsafe { &*sys::mpv_wait_event(self.raw.as_ptr(), 0.0) };
        if event.event_id == sys::mpv_event_id_MPV_EVENT_NONE {
            return None;
        }
        // SAFETY: `event` is the event that mpv_wait_event returned just now, and the handle is
        // used from one thread at a time in the functions that read events.
        Some(unsafe { convert_event(event) })
    }

    /// Set the function that mpv calls from one of its threads when it has new events.
    ///
    /// The function shall not block. It shall not call a function of this handle.
    /// A new call replaces the earlier function. After this call returns, mpv does not call the earlier function.
    pub fn set_wakeup(&mut self, callback: Option<WakeupCallback>) {
        let new = callback.map(|callback| NonNull::from(Box::leak(Box::new(callback))));
        match new {
            // SAFETY: the handle is live. The pointer refers to a leaked box that stays valid until
            // `clear_wakeup` or `Drop` frees it after it removed the callback from mpv.
            Some(pointer) => unsafe {
                sys::mpv_set_wakeup_callback(
                    self.raw.as_ptr(),
                    Some(wakeup_trampoline),
                    pointer.as_ptr().cast::<c_void>(),
                );
            },
            // SAFETY: the handle is live. A null function removes the callback.
            None => unsafe {
                sys::mpv_set_wakeup_callback(self.raw.as_ptr(), None, std::ptr::null_mut());
            },
        }
        // mpv_set_wakeup_callback takes the lock that mpv holds while it calls the callback.
        // When it returns, no thread of mpv is in the old callback. None calls it again.
        if let Some(old) = std::mem::replace(&mut self.wakeup, new) {
            // SAFETY: `old` is a box that this handle leaked, and mpv does not use it any more.
            drop(unsafe { Box::from_raw(old.as_ptr()) });
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.set_wakeup(None);
        // SAFETY: the handle is live and nobody uses it after this call. The function waits until
        // the core is destroyed.
        unsafe { sys::mpv_terminate_destroy(self.raw.as_ptr()) };
    }
}

/// Copy a C string of mpv into a `String`. A null pointer gives an empty string.
///
/// # Safety
///
/// `pointer` shall be null or point to a valid C string.
unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: the caller gives a valid C string.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// Copy an `mpv_node` tree.
///
/// # Safety
///
/// `node` shall point to a valid `mpv_node` whose children are valid for the format.
unsafe fn read_node(node: *const sys::mpv_node) -> Node {
    // SAFETY: the caller gives a valid node. The format rules which union field is valid.
    unsafe {
        let node = &*node;
        match node.format {
            sys::mpv_format_MPV_FORMAT_STRING => Node::String(text(node.u.string)),
            sys::mpv_format_MPV_FORMAT_FLAG => Node::Flag(node.u.flag != 0),
            sys::mpv_format_MPV_FORMAT_INT64 => Node::Int(node.u.int64),
            sys::mpv_format_MPV_FORMAT_DOUBLE => Node::Double(node.u.double_),
            sys::mpv_format_MPV_FORMAT_NODE_ARRAY | sys::mpv_format_MPV_FORMAT_NODE_MAP => {
                let list = &*node.u.list;
                let count = usize::try_from(list.num).unwrap_or(0);
                let is_map = node.format == sys::mpv_format_MPV_FORMAT_NODE_MAP;
                let mut values = Vec::with_capacity(count);
                for index in 0..count {
                    values.push(read_node(list.values.add(index)));
                }
                if is_map {
                    Node::Map(
                        values
                            .into_iter()
                            .enumerate()
                            .map(|(index, value)| (text(*list.keys.add(index)), value))
                            .collect(),
                    )
                } else {
                    Node::Array(values)
                }
            }
            _ => Node::None,
        }
    }
}

/// Copy one event of mpv.
///
/// # Safety
///
/// `event` shall be an event that `mpv_wait_event` returned and that is still valid.
unsafe fn convert_event(event: &sys::mpv_event) -> Event {
    // SAFETY: the data pointer of each event type has the struct that the header of mpv names for
    // this event id. The caller gives a valid event.
    unsafe {
        match event.event_id {
            sys::mpv_event_id_MPV_EVENT_START_FILE => Event::StartFile,
            sys::mpv_event_id_MPV_EVENT_FILE_LOADED => Event::FileLoaded,
            sys::mpv_event_id_MPV_EVENT_PLAYBACK_RESTART => Event::PlaybackRestart,
            sys::mpv_event_id_MPV_EVENT_END_FILE => {
                let end = &*event.data.cast::<sys::mpv_event_end_file>();
                let reason = match end.reason {
                    sys::mpv_end_file_reason_MPV_END_FILE_REASON_EOF => EndFileReason::EndOfFile,
                    sys::mpv_end_file_reason_MPV_END_FILE_REASON_ERROR => EndFileReason::Error,
                    sys::mpv_end_file_reason_MPV_END_FILE_REASON_REDIRECT => {
                        EndFileReason::Redirect
                    }
                    _ => EndFileReason::Stopped,
                };
                Event::EndFile {
                    reason,
                    error: end.error,
                }
            }
            sys::mpv_event_id_MPV_EVENT_PROPERTY_CHANGE => {
                let property = &*event.data.cast::<sys::mpv_event_property>();
                let value = match property.format {
                    sys::mpv_format_MPV_FORMAT_FLAG => {
                        PropertyValue::Flag(*property.data.cast::<c_int>() != 0)
                    }
                    sys::mpv_format_MPV_FORMAT_DOUBLE => {
                        PropertyValue::Double(*property.data.cast::<f64>())
                    }
                    _ => PropertyValue::None,
                };
                Event::PropertyChange {
                    name: text(property.name),
                    value,
                }
            }
            sys::mpv_event_id_MPV_EVENT_COMMAND_REPLY => Event::Reply {
                kind: ReplyKind::Command,
                userdata: event.reply_userdata,
                error: event.error,
            },
            sys::mpv_event_id_MPV_EVENT_SET_PROPERTY_REPLY => Event::Reply {
                kind: ReplyKind::SetProperty,
                userdata: event.reply_userdata,
                error: event.error,
            },
            sys::mpv_event_id_MPV_EVENT_GET_PROPERTY_REPLY => {
                let property = event.data.cast::<sys::mpv_event_property>();
                let value = if event.error < 0
                    || property.is_null()
                    || (*property).format != sys::mpv_format_MPV_FORMAT_NODE
                    || (*property).data.is_null()
                {
                    None
                } else {
                    Some(read_node((*property).data.cast::<sys::mpv_node>()))
                };
                Event::GetPropertyReply {
                    userdata: event.reply_userdata,
                    error: event.error,
                    value,
                }
            }
            sys::mpv_event_id_MPV_EVENT_LOG_MESSAGE => {
                let message = &*event.data.cast::<sys::mpv_event_log_message>();
                Event::LogMessage {
                    prefix: text(message.prefix),
                    text: text(message.text),
                }
            }
            _ => Event::Other,
        }
    }
}
