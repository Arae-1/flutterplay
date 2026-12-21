// SPDX-License-Identifier: GPL-3.0-or-later
//! Navidrome native REST API helpers for playlists and smart playlists.

use flutterplay_types::{ApiError, ApiResult, ErrorKind, Playlist};
use serde_json::{Value, json};

use crate::json as j;
use crate::native_client::NativeClient;

const VALID_OPERATORS: &[&str] = &[
    "is",
    "isNot",
    "gt",
    "lt",
    "before",
    "after",
    "contains",
    "notContains",
    "startsWith",
    "endsWith",
    "inTheRange",
    "inTheLast",
    "notInTheLast",
    "inPlaylist",
    "notInPlaylist",
    "isMissing",
    "isPresent",
];

/// A playlist object as returned by Navidrome's native `/api/playlist` endpoint.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NativePlaylist {
    pub id: String,
    pub name: String,
    pub comment: String,
    pub owner_name: String,
    pub owner_id: String,
    pub public: bool,
    pub song_count: i32,
    pub duration: f64,
    pub size: i64,
    pub path: String,
    pub sync: bool,
    pub updated_at: String,
    pub rules: Option<Value>,
    pub evaluated_at: Option<String>,
}

impl NativePlaylist {
    fn from_value(value: &Value) -> ApiResult<Self> {
        let obj = j::object(value)
            .ok_or_else(|| parse_error("Playlist response must be a JSON object."))?;
        let rules = obj.get("rules").filter(|v| !v.is_null()).cloned();
        let evaluated_at = obj
            .get("evaluatedAt")
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(Self {
            id: j::string(j::get(obj, "id")),
            name: j::string(j::get(obj, "name")),
            comment: j::string(j::get(obj, "comment")),
            owner_name: j::string(j::get(obj, "ownerName")),
            owner_id: j::string(j::get(obj, "ownerId")),
            public: j::boolean(j::get(obj, "public")),
            song_count: j::int(j::get(obj, "songCount")),
            duration: j::double(j::get(obj, "duration")),
            size: j::integer(j::get(obj, "size")),
            path: j::string(j::get(obj, "path")),
            sync: j::boolean(j::get(obj, "sync")),
            updated_at: j::string(j::get(obj, "updatedAt")),
            rules,
            evaluated_at,
        })
    }

    /// True when this playlist carries smart-playlist criteria rules.
    pub fn is_smart(&self) -> bool {
        self.rules.as_ref().is_some_and(|v| !v.is_null())
    }

    /// Raw serialized JSON string for `rules`, or empty when not a smart playlist.
    pub fn rules_json(&self) -> String {
        match &self.rules {
            Some(value) if !value.is_null() => serde_json::to_string(value).unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// Convert this native playlist into a shared [`Playlist`] record.
    pub fn to_playlist(&self) -> Playlist {
        Playlist {
            id: self.id.clone(),
            name: self.name.clone(),
            owner: self.owner_name.clone(),
            is_public: self.public,
            song_count: self.song_count,
            duration_ms: (self.duration * 1000.0).round() as i64,
            updated_at: self.updated_at.clone(),
            cover_art_id: String::new(),
            is_smart: self.is_smart(),
            comment: self.comment.clone(),
            rules_json: self.rules_json(),
        }
    }
}

fn parse_error(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::Parse, message, 0)
}

fn validate_group(value: &Value, is_top_level: bool) -> ApiResult<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| parse_error("Smart playlist rules must be a JSON object."))?;

    let has_all = obj.contains_key("all");
    let has_any = obj.contains_key("any");

    if has_all && has_any {
        return Err(parse_error(
            "Smart playlist rule group cannot contain both 'all' and 'any'.",
        ));
    }
    if !has_all && !has_any {
        return Err(parse_error(
            "Smart playlist rule group must contain either 'all' or 'any'.",
        ));
    }

    let key = if has_all { "all" } else { "any" };
    let items = obj
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| parse_error(format!("Smart playlist '{key}' must be a JSON array.")))?;

    if items.is_empty() {
        return Err(parse_error(format!(
            "Smart playlist '{key}' group must not be empty."
        )));
    }

    for item in items {
        validate_condition(item)?;
    }

    if is_top_level {
        if let Some(order) = obj.get("order") {
            let valid = order
                .as_str()
                .is_some_and(|s| s == "asc" || s == "desc");
            if !valid {
                return Err(parse_error(
                    "Smart playlist 'order' must be 'asc' or 'desc'.",
                ));
            }
        }
        if let Some(limit_percent) = obj.get("limitPercent") {
            let valid = limit_percent
                .as_i64()
                .is_some_and(|n| (1..=100).contains(&n));
            if !valid {
                return Err(parse_error(
                    "Smart playlist 'limitPercent' must be an integer between 1 and 100.",
                ));
            }
        }
    }

    Ok(())
}

fn validate_condition(value: &Value) -> ApiResult<()> {
    let obj = value
        .as_object()
        .ok_or_else(|| parse_error("Smart playlist condition must be a JSON object."))?;

    if obj.contains_key("all") || obj.contains_key("any") {
        return validate_group(value, false);
    }

    if obj.len() != 1 {
        return Err(parse_error(
            "Smart playlist leaf condition must contain exactly one operator.",
        ));
    }

    let (op, operand) = obj.iter().next().expect("len == 1");
    if !VALID_OPERATORS.contains(&op.as_str()) {
        return Err(parse_error(format!(
            "Unknown smart playlist operator '{op}'."
        )));
    }

    let fields = operand.as_object().ok_or_else(|| {
        parse_error(format!(
            "Smart playlist operator '{op}' value must be a JSON object."
        ))
    })?;
    if fields.is_empty() {
        return Err(parse_error(format!(
            "Smart playlist operator '{op}' must specify at least one field."
        )));
    }

    Ok(())
}

/// Validate a Navidrome smart-playlist criteria JSON string and return the parsed value.
///
/// Enforces:
/// - valid JSON object
/// - top-level `all` XOR `any` (non-empty array)
/// - nested `all`/`any` groups and known leaf operators
/// - optional `order` is `"asc"` or `"desc"`
/// - optional `limitPercent` is an integer in `1..=100`
pub fn validate_smart_playlist_rules(rules_json: &str) -> ApiResult<Value> {
    let value: Value = serde_json::from_str(rules_json)
        .map_err(|error| parse_error(format!("Invalid smart playlist JSON: {error}")))?;
    validate_group(&value, true)?;
    Ok(value)
}

fn parse_playlist_list(value: &Value) -> ApiResult<Vec<NativePlaylist>> {
    let items = value
        .as_array()
        .ok_or_else(|| parse_error("Playlist list response must be a JSON array."))?;
    items.iter().map(NativePlaylist::from_value).collect()
}

fn playlist_body(name: &str, comment: &str, is_public: bool, rules: &Value) -> Value {
    json!({
        "name": name,
        "comment": comment,
        "public": is_public,
        "rules": rules,
    })
}

/// List all playlists from `GET /api/playlist`.
pub async fn list_playlists(client: &NativeClient) -> ApiResult<Vec<NativePlaylist>> {
    let value = client.get_json("api/playlist").await?;
    parse_playlist_list(&value)
}

/// Fetch one playlist from `GET /api/playlist/{id}`.
pub async fn get_playlist(client: &NativeClient, id: &str) -> ApiResult<NativePlaylist> {
    let value = client.get_json(&format!("api/playlist/{id}")).await?;
    NativePlaylist::from_value(&value)
}

/// Create a smart playlist via `POST /api/playlist`.
pub async fn create_smart_playlist(
    client: &NativeClient,
    name: &str,
    comment: &str,
    is_public: bool,
    rules: &Value,
) -> ApiResult<NativePlaylist> {
    let body = playlist_body(name, comment, is_public, rules);
    let value = client.post_json("api/playlist", &body).await?;
    NativePlaylist::from_value(&value)
}

/// Update a smart playlist via `PUT /api/playlist/{id}`.
pub async fn update_smart_playlist(
    client: &NativeClient,
    id: &str,
    name: &str,
    comment: &str,
    is_public: bool,
    rules: &Value,
) -> ApiResult<NativePlaylist> {
    let body = playlist_body(name, comment, is_public, rules);
    let value = client
        .put_json(&format!("api/playlist/{id}"), &body)
        .await?;
    NativePlaylist::from_value(&value)
}

/// Delete a playlist via `DELETE /api/playlist/{id}`.
pub async fn delete_playlist(client: &NativeClient, id: &str) -> ApiResult<()> {
    client.delete(&format!("api/playlist/{id}")).await
}
