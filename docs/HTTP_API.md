# Flutterplay HTTP and WebSocket API

This document describes the HTTP and WebSocket API for remote control applications.
The server listens on HTTP/1.1 under the `/api/v1` base path.

## Authentication

The server checks authentication on every endpoint under `/api/v1` except `GET /api/v1/health`.
When the server has an empty token, it allows all requests without authentication.
When the server has a non-empty token, you must send the token in each request.

You can send the token in one of two ways:

1. Add the `Authorization: Bearer <token>` HTTP header.
2. Add the `token=<token>` query parameter to the request URL.

If the token is missing or wrong, the server returns HTTP `401 Unauthorized` with JSON body `{"error":"unauthorized"}`.

## Cross-Origin Resource Sharing (CORS)

When you enable CORS in the server configuration, the server adds these headers to every response:

- `Access-Control-Allow-Origin: *`
- `Access-Control-Allow-Methods: GET, POST, PUT, PATCH, DELETE, OPTIONS`
- `Access-Control-Allow-Headers: Authorization, Content-Type`

For `OPTIONS` preflight requests, the server returns HTTP `204 No Content`.

## Request and response format

Send JSON request bodies with UTF-8 encoding.
The server returns JSON responses with `Content-Type: application/json; charset=utf-8`, except for `GET /api/v1/covers/{id}`.

Command endpoints queue a command in the core and return HTTP `200 OK` with this JSON body:

```json
{
  "ok": true,
  "command_id": 42
}
```

When an error occurs, the server returns a 4xx or 5xx HTTP status code with this JSON body:

```json
{
  "error": "error message"
}
```

Query parameter rules:

- Boolean parameters accept `1`, `true`, or `yes` (case-insensitive).
- Path segments support percent-decoding for item identifiers.

---

## Health and status

### `GET /api/v1/health`

Check server availability without authentication.

Response (`200 OK`):

```json
{
  "ok": true,
  "version": "0.1.0",
  "auth_required": true
}
```

### `GET /api/v1/status`

Get the full current state snapshot.

Response (`200 OK`): JSON object with fields `session`, `player`, `stream_info`, `queue`, `queue_order`, `play_order`, `equalizer`, `replay_gain`, `sleep_timer`, `scrobble`, `offline`, and `downloads`.

---

## Player control

### `GET /api/v1/player`

Get the current player state and active stream metadata.

Response (`200 OK`): JSON object with fields `player` and `stream_info`.

### `POST /api/v1/player/play`

Resume playback.

Response (`200 OK`): Command acknowledgment (`ok`, `command_id`).

### `POST /api/v1/player/pause`

Pause playback.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/player/toggle`

Toggle between play and pause.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/player/stop`

Stop playback.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/player/next`

Skip to the next song in the queue.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/player/previous`

Go back to the previous song in the queue.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/player/seek`

Seek to a position in the current song.

Request body:

```json
{
  "position_ms": 15000
}
```

- `position_ms` (integer, required): Target playback position in milliseconds.

Response (`200 OK`): Command acknowledgment.

### `PUT /api/v1/player/volume`

Set the playback volume.

Request body:

```json
{
  "volume": 65
}
```

- `volume` (integer, required): Target volume level.

Response (`200 OK`): Command acknowledgment.

### `PUT /api/v1/player/speed`

Set playback speed and pitch correction.
Provide at least one field in the request body.

Request body:

```json
{
  "speed": 1.25,
  "pitch_correction": true
}
```

- `speed` (number, optional): Playback speed multiplier.
- `pitch_correction` (boolean, optional): Enable or disable pitch correction.

Response (`200 OK`): Command acknowledgment.

### `PUT /api/v1/player/modes`

Update playback mode flags.
Provide at least one field in the request body.

Request body:

```json
{
  "shuffle": true,
  "repeat": "all",
  "shuffle_style": "random",
  "auto_continue": true,
  "repeat_count": 1,
  "stop_after_current": false
}
```

- `shuffle` (boolean, optional): Enable or disable shuffle mode.
- `repeat` (string, optional): Repeat mode. Allowed values: `"off"`, `"all"`, `"one"`.
- `shuffle_style` (string, optional): Shuffle algorithm. Allowed values: `"random"`, `"by_album"`, `"byalbum"`, `"weighted"`.
- `auto_continue` (boolean, optional): Enable or disable auto-continue.
- `repeat_count` (integer, optional): Repeat count value.
- `stop_after_current` (boolean, optional): Stop playback after the current song ends.

Response (`200 OK`): Command acknowledgment.

### `PUT /api/v1/player/crossfade`

Set the crossfade duration.

Request body:

```json
{
  "seconds": 3
}
```

- `seconds` (integer, required): Crossfade duration in seconds.

Response (`200 OK`): Command acknowledgment.

---

## Sleep timer

### `GET /api/v1/sleep-timer`

Get the current sleep timer state.

Response (`200 OK`): `SleepTimerStateDto` JSON object.

### `POST /api/v1/sleep-timer`

Start the sleep timer.
Provide either `minutes` or `mode`.
If you provide both fields, the server uses `minutes`.

Request body:

```json
{
  "minutes": 15
}
```

Or:

```json
{
  "mode": "end_of_song"
}
```

- `minutes` (integer, optional): Timer duration in minutes.
- `mode` (string, optional): End-of-item mode. Allowed values: `"off"`, `"time"`, `"end_of_song"`, `"end_of_album"`, `"end_of_queue"`.

Response (`200 OK`): Command acknowledgment.

### `DELETE /api/v1/sleep-timer`

Cancel the active sleep timer.

Response (`200 OK`): Command acknowledgment.

---

## Queue

### `GET /api/v1/queue`

Get the current playback queue and order state.

Response (`200 OK`):

```json
{
  "entries": [],
  "queue_order": [],
  "play_order": [],
  "current_entry_id": 0,
  "queue_index": null
}
```

### `POST /api/v1/queue/play`

Replace the queue with the given songs and start playback.

Request body:

```json
{
  "song_ids": ["song-1", "song-2"],
  "start": 0,
  "shuffled": false
}
```

- `song_ids` (array of strings, required): Song identifiers to play.
- `start` (integer, optional, default `0`): Zero-based start index when `shuffled` is `false`.
- `shuffled` (boolean, optional, default `false`): Shuffle the songs before playback starts.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/append`

Append songs to the end of the queue.

Request body:

```json
{
  "song_ids": ["song-3"]
}
```

- `song_ids` (array of strings, required): Song identifiers to append.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/play-next`

Insert songs immediately after the current song in the queue.

Request body:

```json
{
  "song_ids": ["song-4"]
}
```

- `song_ids` (array of strings, required): Song identifiers to insert.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/play-index`

Play the queue entry at the given index.

Request body:

```json
{
  "index": 0
}
```

- `index` (integer, required): Zero-based queue index.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/{idx}/play`

Play the queue entry at path index `{idx}`.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/move`

Move a queue entry to a new position.
Provide either `entry_id` or `from`.

Request body:

```json
{
  "from": 0,
  "to": 2
}
```

- `entry_id` (integer, optional): Unique identifier of the queue entry.
- `from` (integer, optional): Current zero-based queue index.
- `to` (integer, required): Target zero-based queue index.

Response (`200 OK`): Command acknowledgment.

### `DELETE /api/v1/queue/{idx}`

Remove the queue entry at path index `{idx}`.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/queue/remove`

Remove one or more queue entries by entry identifier.

Request body:

```json
{
  "entry_ids": [101, 102]
}
```

- `entry_ids` (array of integers, required): Queue entry identifiers to remove.

Response (`200 OK`): Command acknowledgment.

### `DELETE /api/v1/queue`

Clear all entries from the queue.

Response (`200 OK`): Command acknowledgment.

### `GET /api/v1/queue/share`

Encode the current queue into a shareable queue code.

Response (`200 OK`):

```json
{
  "code": "...",
  "song_ids": ["song-1", "song-2"]
}
```

### `POST /api/v1/queue/import`

Decode a shareable queue code and load its songs into the queue.

Request body:

```json
{
  "code": "...",
  "mode": "append"
}
```

- `code` (string, required): Encoded queue code.
- `mode` (string, optional): Import behavior. Use `"append"` to append songs, or use `"play_next"` to insert songs next. Omit `mode` or use any other value to replace the queue and play from index `0`.

Response (`200 OK`): Command acknowledgment.

---

## Search and library

### Common library query parameters

These query parameters apply to `GET /api/v1/library/albums`, `GET /api/v1/library/artists`, `GET /api/v1/library/songs`, `GET /api/v1/library/genres`, and `GET /api/v1/playlists`:

- `offset` (integer, default `0`, minimum `0`): Zero-based result offset.
- `limit` (integer, default `50`, range `1` to `500`): Maximum items per page.
- `sort` (string, optional): Sort field name.
- `desc` (boolean, default `false`): Sort in descending order.
- `q` or `query` (string, optional): Text filter.
- `album_id` (string, optional): Filter by album identifier.
- `artist_id` (string, optional): Filter by artist identifier.
- `genre` (string, optional): Filter by genre name.
- `playlist_id` (string, optional): Filter by playlist identifier.
- `playlist_owner` (string, optional): Filter by playlist owner.
- `shared_playlists_only` (boolean, default `false`): Return shared playlists only.
- `starred_only` (boolean, default `false`): Return starred items only.
- `playable_only` (boolean, default `false`): Return playable items only.

### `GET /api/v1/search`

Search artists, albums, and songs.

Query parameters:

- `q` or `query` (string, optional): Search text.
- `limit` (integer, default `20`, range `1` to `200`): Maximum items per category.
- `offset` (integer, default `0`, minimum `0`): Zero-based result offset.
- `sort` (string, optional): Sort field name.
- `desc` (boolean, default `false`): Sort in descending order.

Response (`200 OK`): `SearchResultsDto` JSON object.

### `GET /api/v1/library/albums`

List albums in the library.

Response (`200 OK`): Paginated `PageDto` of `AlbumDto` items.

### `GET /api/v1/library/albums/{id}`

Get one album and its songs.

Response (`200 OK`): JSON object with fields `album` and `songs`.

### `GET /api/v1/library/artists`

List artists in the library.

Response (`200 OK`): Paginated `PageDto` of `ArtistDto` items.

### `GET /api/v1/library/artists/{id}`

Get one artist, artist biography metadata, and albums.

Response (`200 OK`): JSON object with fields `artist`, `info`, and `albums`.

### `GET /api/v1/library/songs`

List songs in the library.

Response (`200 OK`): Paginated `PageDto` of `SongDto` items.

### `GET /api/v1/library/songs/{id}`

Get metadata for one song.

Response (`200 OK`): `SongDto` JSON object.

### `GET /api/v1/library/genres`

List genres in the library.

Response (`200 OK`): Paginated `PageDto` of `GenreDto` items.

### `GET /api/v1/library/home`

Get home album lists.

Query parameters:

- `kind` (string, default `"recent"`): Home list kind.

Response (`200 OK`): `HomeAlbumsDto` JSON object.

### `GET /api/v1/library/history`

Get play history entries.

Query parameters:

- `sort` (string, optional): Sort field name.
- `desc` (boolean, default `true`): Sort in descending order.

Response (`200 OK`): JSON array of `PlayHistoryEntryDto` items.

### `GET /api/v1/library/stats`

Get listening statistics.

Query parameters:

- `since_ms` (integer, default `0`): Start timestamp in milliseconds.
- `until_ms` (integer, default `0`): End timestamp in milliseconds.
- `limit` (integer, default `10`, range `1` to `100`): Maximum top items per category.

Response (`200 OK`): `ListeningStatsReportDto` JSON object.

### `GET /api/v1/covers/{id}`

Fetch cover art image bytes for cover identifier `{id}`.

Query parameters:

- `size` (integer, default `0`, minimum `0`): Requested image size in pixels.
- `offline` (boolean, default `true`): Allow cached offline cover art.

Response (`200 OK`): Raw image bytes. The server sets `Content-Type` to `image/png`, `image/jpeg`, `image/webp`, `image/gif`, or `application/octet-stream`.

### `GET /api/v1/lyrics`

Fetch lyrics for a song.

Query parameters:

- `song_id` (string, optional): Song identifier.
- `artist` (string, optional): Artist name.
- `title` (string, optional): Song title.
- `album` (string, optional): Album name.
- `duration_ms` (integer, default `0`): Song duration in milliseconds.

Response (`200 OK`): `LyricsResultDto` JSON object.

---

## Playlists

### `GET /api/v1/playlists`

List playlists.
This endpoint accepts the common library query parameters.

Response (`200 OK`): Paginated `PageDto` of `PlaylistDto` items.

### `GET /api/v1/playlists/{id}`

Get one playlist and its songs.

Response (`200 OK`): JSON object with fields `playlist` and `songs`.

### `POST /api/v1/playlists`

Create a new playlist.

Request body:

```json
{
  "name": "Road Trip",
  "public": false,
  "song_ids": ["song-1"],
  "from_queue": false
}
```

- `name` (string, required): Playlist name.
- `public` (boolean, optional, default `false`): Visibility flag.
- `song_ids` (array of strings, optional, default `[]`): Initial song identifiers when `from_queue` is `false`.
- `from_queue` (boolean, optional, default `false`): Create the playlist from the current queue instead of `song_ids`.

Response (`200 OK`): Command acknowledgment.

### `PATCH /api/v1/playlists/{id}`

Update a playlist name or visibility.
Provide at least one field in the request body.

Request body:

```json
{
  "name": "New Name",
  "public": true
}
```

- `name` (string, optional): New playlist name.
- `public` (boolean, optional): New visibility flag.

Response (`200 OK`): Command acknowledgment.

### `DELETE /api/v1/playlists/{id}`

Delete playlist `{id}`.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/playlists/{id}/songs`

Add songs to playlist `{id}`.

Request body:

```json
{
  "song_ids": ["song-2", "song-3"]
}
```

- `song_ids` (array of strings, required): Song identifiers to add.

Response (`200 OK`): Command acknowledgment.

### `DELETE /api/v1/playlists/{id}/songs`

Remove one song from playlist `{id}` by zero-based row index.
Provide `row` as a query parameter or in the JSON request body.
If you provide both, the server uses the `row` query parameter.

Query parameter:

- `row` (integer, optional): Zero-based row index.

Request body:

```json
{
  "row": 0
}
```

- `row` (integer, required when you omit the query parameter): Zero-based row index.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/playlists/{id}/play`

Play all songs in playlist `{id}`.

Request body (optional):

```json
{
  "start": 0,
  "shuffled": false
}
```

- `start` (integer, optional, default `0`): Zero-based start index when `shuffled` is `false`.
- `shuffled` (boolean, optional, default `false`): Shuffle the playlist songs before playback starts.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/playlists/{id}/queue`

Add all songs in playlist `{id}` to the queue.

Request body (optional):

```json
{
  "next": false
}
```

- `next` (boolean, optional, default `false`): Insert songs after the current song when `true`, or append to the end when `false`.

Response (`200 OK`): Command acknowledgment.

---

## Annotations

### `POST /api/v1/star`

Star or unstar an item.

Request body:

```json
{
  "kind": "song",
  "id": "song-1",
  "starred": true
}
```

- `kind` (string, required): Item kind. Allowed values: `"song"`, `"album"`, `"artist"`.
- `id` (string, required): Item identifier.
- `starred` (boolean, optional, default `true`): Set `true` to star or `false` to unstar.

Response (`200 OK`): Command acknowledgment.

### `POST /api/v1/rate`

Set the user rating for a song.

Request body:

```json
{
  "song_id": "song-1",
  "rating": 5
}
```

- `song_id` (string, required): Song identifier.
- `rating` (integer, required): Rating value.

Response (`200 OK`): Command acknowledgment.

---

## Equalizer and ReplayGain

### `GET /api/v1/equalizer`

Get the equalizer state and built-in presets.

Response (`200 OK`): JSON object with fields `state` and `presets`.

### `PUT /api/v1/equalizer`

Update equalizer settings or apply a preset.
Provide at least one field in the request body.

Request body:

```json
{
  "enabled": true,
  "auto_headroom": true,
  "preamp_db": 0.0,
  "gains_db": [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
  "preset_id": "rock"
}
```

- `enabled` (boolean, optional): Enable or disable the equalizer.
- `auto_headroom` (boolean, optional): Enable or disable automatic headroom.
- `preamp_db` (number, optional): Preamp gain in decibels.
- `gains_db` (array of 10 numbers, optional): Band gains in decibels.
- `preset_id` (string, optional): Built-in preset identifier to apply.

Response (`200 OK`): Command acknowledgment.

### `GET /api/v1/replay-gain`

Get the current ReplayGain settings.

Response (`200 OK`): `ReplayGainSettingsDto` JSON object.

### `PUT /api/v1/replay-gain`

Update ReplayGain settings.

Request body:

```json
{
  "mode": "track",
  "preamp_db": 0.0,
  "fallback_db": 0.0,
  "prevent_clipping": true
}
```

- `mode` (string, optional): ReplayGain mode. Allowed values: `"off"`, `"track"`, `"album"`, `"auto"`.
- `preamp_db` (number, optional): Preamp gain in decibels.
- `fallback_db` (number, optional): Fallback gain in decibels.
- `prevent_clipping` (boolean, optional): Enable or disable clipping prevention.

Response (`200 OK`): Command acknowledgment.

---

## Radio

### `GET /api/v1/radio`

List internet radio stations.

Response (`200 OK`): JSON array of `InternetRadioStationDto` items.

### `POST /api/v1/radio/{id}/play`

Play internet radio station `{id}`.
If you omit `stream_url`, the server looks up station `{id}` from the station list.

Request body (optional):

```json
{
  "name": "Station Name",
  "stream_url": "https://example.com/stream",
  "cover_art_id": "cover-1"
}
```

- `name` (string, optional): Station display name.
- `stream_url` (string, optional): Direct audio stream URL.
- `cover_art_id` (string, optional): Cover art identifier.

Response (`200 OK`): Command acknowledgment.

---

## Offline mode

### `GET /api/v1/offline`

Get the offline state, active downloads, and offline storage snapshot.

Response (`200 OK`): JSON object with fields `state`, `downloads`, and `snapshot`.

### `PUT /api/v1/offline/mode`

Enable or disable offline mode.

Request body:

```json
{
  "offline": true
}
```

- `offline` (boolean, required): Set `true` for offline mode or `false` for online mode.

Response (`200 OK`): Command acknowledgment.

---

## WebSocket events

### `GET /api/v1/ws`

Connect to `GET /api/v1/ws` with an HTTP WebSocket upgrade request.
You must include the `Sec-WebSocket-Key` header.
When the server has a non-empty token, send the token in the `Authorization: Bearer <token>` header or in the `token` query parameter.

Immediately after the handshake completes, the server sends a `snapshot` event with the full state.
If a slow client misses broadcast messages, the server sends a fresh `snapshot` event.
The server answers WebSocket `Ping` frames with `Pong` frames.

Each text message is a JSON object with an `event` field.
Events with a payload include a `data` field:

```json
{
  "event": "player",
  "data": { "...": "..." }
}
```

Unit events without a payload omit the `data` field:

```json
{
  "event": "play_ended"
}
```

### Event list

- `snapshot`: Full `ApiSnapshotDto` object.
- `session`: `SessionStateDto` object.
- `player`: `PlayerStateDto` object.
- `play_began`: `SongDto` object for the started song.
- `play_ended`: No `data` field. The server sends this event when playback ends.
- `seeked`: Object with `position_ms` (integer).
- `stream_info`: `StreamInfoDto` object.
- `queue`: Object with `entries` (array of `QueueEntryDto`).
- `queue_order`: Array of queue entry identifiers (integers).
- `play_order`: Array of `PlayOrderEntryDto` objects.
- `equalizer`: `EqualizerStateDto` object.
- `replay_gain`: `ReplayGainSettingsDto` object.
- `sleep_timer`: `SleepTimerStateDto` object.
- `sleep_timer_finished`: No `data` field. The server sends this event when the sleep timer finishes.
- `scrobble`: `ScrobbleStateDto` object.
- `offline`: `OfflineStateDto` object.
- `downloads`: `DownloadsStateDto` object.
- `library_changed`: Object with `revision` (integer).
- `notice`: `NoticeDto` object.
