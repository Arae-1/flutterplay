// SPDX-License-Identifier: GPL-3.0-or-later
//! Local HTTP REST and WebSocket remote-control server for flutterplay.

pub mod auth;
pub mod dto;
pub mod routes;
pub mod server;
pub mod state;
pub mod ws;

pub use server::{HttpServerConfig, HttpServerHandle, HttpServerStatus, WebUiAssets};
pub use state::{ApiSnapshot, ApiSnapshotDto, WsEvent};
