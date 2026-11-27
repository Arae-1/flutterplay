<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay for Android: group listening design (draft)

This document defines the user interface of group listening for the Android app of flutterplay.
It is a draft. Group listening is not in version 1. Read [ANDROID_DESIGN.md](ANDROID_DESIGN.md), section 1, first.
The technical decisions of the app are in [ANDROID_ARCHITECTURE.md](ANDROID_ARCHITECTURE.md).
The desktop behaviour is in `DESIGN.md`, section 6 (group playing).

Source of each fact in this document:

- **Verified in code** means that the code of this repository gives the fact. The file is named in brackets.
- **Design** means a choice of this draft. The choice needs a decision by the user (section 14).
- **Guess** means an assumption that no code or test shows yet.

## 1. Purpose and scope

Group listening lets two or more phones play the same queue at the same time.
One device hosts the group. Other devices join it with a join key.
Each device streams the songs from the Navidrome server with its own account.

Version 1 of group listening on Android (design):

- Host a group. Choose a group name, a display name, and a mode.
- Find a group on the local network, or join with an address and a join key.
- Show the session: the members, the mode, the join key (host only), and the state of this device.
- Control the group queue as allowed by the mode: add, remove, reorder, and play an item, and clear the queue.
- Mute this device. Set the audio offset of this device.
- Leave a group. End a group (host only). Remove a member (host only).
- Show the reconnect state and the errors of join, of the session, and of commands.

Not in version 1. Do not build the user interface for these:

- Suggestions (mode "Host controls, others suggest"). The core supports them. Section 14 asks for a decision.
- Notifications about group events. The Android `Notifier` is not in version 1 (see `ANDROID_ARCHITECTURE.md`, the list of parts that version 1 does not have).
- Offline use. A group never uses the offline cache (`OFFLINE_UI.md`, D8 and section 2).
- Crossfade and ReplayGain in a group. The desktop app does not run them in a group.
- Tablet, foldable, and Wear layouts (`ANDROID_DESIGN.md`, section 2).
- Group listening with a server that differs between the devices. The join probe only warns (see section 3.3).

## 2. Terms

Use these words in every screen. Do not use other words for these things.

| Term | Meaning | Do not use |
|---|---|---|
| Group | The group of devices that play together. | Session, room, party |
| Host | The device that runs the group and owns the queue. | Server, master |
| Member | A device that joined the group. The host is not a member in the lists. | Guest (only in code comments) |
| Join key | The six-character key that a device needs to join. | Password, code, PIN |
| Group name | The label of the group. The host chooses it. | Room name |
| Display name | The name of a device in the member list and in the queue. | Nickname |
| Mode | Who controls the queue: "Everyone controls" or "Host controls, others suggest". | Permission, role |
| Suggestion | A song that a member sends to the host in the mode "Host controls, others suggest". | Request, proposal |

Verified in code: the mode names in the desktop app are "Everyone controls" and "Host controls, others suggest"
(`src/ui/shim/grouptexts.cpp`). The core enum has the values `Equal = 1` and `HostControl = 2` (`rust/crates/flutterplay-group-wire/src/state.rs`).

## 3. How a group works

### 3.1 Start and find a group

- The host starts a group with a group name, a display name, a mode, and a port. Port 0 selects a free port
  (`rust/crates/flutterplay-core/src/types.rs`, `Command::GroupHost`).
- The host announces the group with the service `_flutterplay._tcp` on the local network. Verified in code: `DESIGN.md`, section 6.3.
- A joining device lists the groups that it finds. It can also type the address, the port, and the join key. This is the fallback
  when discovery does not work (`DESIGN.md`, section 6.3).
- The join key has six characters from `0-9`, `A-Z`, and `a-z`. The key is case-sensitive. The key is never in the discovery records
  (`rust/crates/flutterplay-group-crypto/src/join_key.rs`, `DESIGN.md`, section 6.3).
- A group that uses another version of the app, or that does not accept new members, is shown but cannot be joined
  (`DESIGN.md`, section 6.3).

### 3.2 What the group synchronises

Verified in code (`GroupState` in `rust/crates/flutterplay-core/src/types.rs`):

- The group queue: each item has an item id, the song, and the name of the member that added it.
- The current item, the next item (loaded early on every device, for a gapless start), and the playing state.
- The position. The devices share one group clock. The design goal is a difference of about 20 ms (`DESIGN.md`, section 6.1).
  Guess: the goal is not reached on Android. No Android device test exists yet (`RUST_PLAN.md`, milestone A3).
- Shuffle and repeat.
- The group name, the members, the mode, and the suggestions.

Per device, not synchronised:

- Mute (ends when the device leaves the group).
- Audio offset, from -500 to 500 ms. A positive value plays later.
- Output device, stream quality, and sleep timer (Design: these stay local; section 14 asks to confirm the sleep timer).

Verified in code: the group owns the playback speed while it runs. The speed and the pitch of the user return when the group ends
(`rust/crates/flutterplay-core/src/types.rs`, field of the speed state).

### 3.3 Accounts and servers

- Each device streams from the Navidrome server with its own account (`DESIGN.md`, section 6.2).
- A member must have every song of the group on its own server account. The join probe checks a sample song.
  When the probe fails, the state field `other_server_suspected` is true. The join is not blocked. The text
  "This group may use a different server." shows (Design, from the desktop text in `GroupPage.qml`).

### 3.4 Modes and limits

- Mode "Everyone controls": every member can change the queue and the playback.
- Mode "Host controls, others suggest": only the host changes the queue and the playback. A member sends a suggestion.
  A member cannot seek (verified by the test in `DESIGN.md`, section 6.14 and by `GroupState::can_control`).
- Group size: 8 devices (`DESIGN.md`, section 6.4a).
- Suggestions: 20 for each member (`DESIGN.md`, section 6.14).
- Group name: at most 250 UTF-16 units after sanitising. Control and format characters are removed (`DESIGN.md`, section 6.3).
- The host name default is the Navidrome user name. An empty display name becomes "Host" (`DESIGN.md`, section 6.3).

### 3.5 Leave, end, and remove

- A member leaves. The device pauses. The own queue of the device returns (paused, at the old position). Verified: `DESIGN.md`, section 6.14.
- The host ends the group. The group ends for every member.
- The host removes a member (core: `GroupKick`). The join key changes. The removed device cannot join again with the old key.
  The desktop tooltip says: "Remove this member. The join key changes."

### 3.6 Connection loss and reconnect

Verified in code (`DESIGN.md`, section 6.4a):

- Each peer sends a ping every 2 s. A peer with no frame for 5 s is lost.
- A member that loses the host stays in the group (`reconnecting` is true). The player pauses and stops to follow the host.
- The member tries again after 0.5 s, 1 s, 2 s, 4 s, and 8 s. The member gives up after 60 s in total.
  The group then ends for the member with the error `ConnectionLost`, and the own queue returns.
- Some errors are not retried. These errors end the group at once: `Kicked`, `SessionEnded`, `WrongKey`, `JoinClosed`,
  `VersionMismatch`, `HandshakeFailed`.
- A rejoin is a full join. It uses a new snapshot of the host. The join key must still be valid.

### 3.7 Offline mode

- In offline mode the core cannot host or join a group. `GroupState::available` is false (`OFFLINE_UI.md`, D8).
- A device in a group cannot enable offline mode. The switch is disabled with the tooltip "Not available while you are in a group" (`OFFLINE_UI.md`, section 7.9).

## 4. Core and UniFFI status

The table shows what exists. "Core" means the Rust crates. "UniFFI" means `CoreHandle` in `rust/crates/flutterplay-android`.

| Item | Core | UniFFI (`CoreHandle`) | Note |
|---|---|---|---|
| Group commands (`Command::Group*`, 22 variants) | Yes | No | `handle.rs` has no group method. |
| Group state (`Update::Group`) | Yes | No | `CoreHandle.start` drops it (`_ => {}`). |
| Group events (`Update::GroupEvent`) | Yes | No | Dropped in `CoreHandle.start`. |
| Groups found (`Update::GroupsFound`) | Yes | No | Dropped in `CoreHandle.start`. |
| Notices (`Update::Notice`) | Yes | No | Dropped in `CoreHandle.start`. |
| Platform group (`Platform.group`) | Field exists | Set to `None` | `rust/crates/flutterplay-android/src/handle.rs`. Without it the device cannot host or join. |
| Clock for the group | Trait `Clock` | No | Needs a clock on `CLOCK_MONOTONIC_RAW` (`RUST_PLAN.md`, the clock rule). |
| Discovery publisher and browser | Traits | No | Needs `NsdManager` behind the traits (`RUST_PLAN.md`, the discovery rule). |
| Group transport on Android | Not verified | No | `Platform.transport` is a plain HTTP transport. The group transport must be checked. |
| Exact position and small speed changes on the player | Trait of the player | Not verified | Needs a device test (`RUST_PLAN.md`, milestone A3). |

Verified in code: the core sends codes and parameters, not translated text. The UI translates them
(`RUST_PLAN.md`, the text rule). The Android app needs its own string resources for group texts.

## 5. Entry points

Version 1 uses these entry points (design):

- **E1, player overflow sheet.** A row "Group" opens the group sheet (section 6.1) when the device is not in a group.
  It opens the group screen (section 6.3) when the device is in a group.
- **E2, player chip row.** A chip "Group" with the group name shows only while the device is in a group.
  The chip opens the group screen. The chip uses the same height and gap as the other chips (32 dp and 8 dp, `ANDROID_DESIGN.md`, section 4).
- **E3, Queue screen banner.** While the device is in a group, a line at the top of the Queue screen shows the group name and the mode.
  The line opens the group screen. It replaces the line "Playing from ..." (`ANDROID_DESIGN.md`, section 7.7).

Do not add a tab to the bottom bar. Do not add a key to the mini player pill. The pill keeps its four keys (`ANDROID_DESIGN.md`, section 5.2).
Section 14 asks whether the user wants a "Group" row in the More menu.

## 6. Screens and sheets

### 6.1 Start a group (sheet)

A modal bottom sheet. It opens from E1.

Fields, from top to bottom:

1. Group name. A text field. The default is the user name and the text "'s group" (for example "Anna's group").
   The label is "Group name". The field has at most 250 characters.
2. Your name. A text field. The default is the Navidrome user name. An empty value becomes "Host" (section 3.4).
3. Mode. A two-option button group: "Everyone controls" and "Host controls, others suggest". The first option is the default.
   The selected option uses the colour `primary-container`.

Button "Start" fills the width at the bottom of the sheet. It is disabled while the group name is empty.
While the group starts, the button shows the Material loading indicator.

Errors:

- "The group cannot start. Check the network, and try again." (desktop: "The port is in use, or the device cannot accept connections.")
- "Groups are not available in offline mode." Shown when `available` is false (section 3.7).

On success the sheet closes and the group screen opens (section 6.3).

Design: no port field in version 1. Section 14 asks whether the user wants one.

### 6.2 Join a group (sheet)

A modal bottom sheet. It opens from E1 when the device is not in a group.

Top part: the list of groups that the device finds. A search starts when the sheet opens.

- Each row shows: the group name (one line, `bodyLarge`), and the host name and the member count (one line, `bodyMedium`, colour `on-surface-variant`).
  The text is "Host name · 2 members". Use the plural form for the count.
- A row that cannot join shows its reason in the second line instead of the count:
  "Not accepting new members" or "Uses a different version of the app".
- While the search runs, the Material loading indicator shows under the list.
- When the search finds nothing: "No groups found".

Below the list: a check box "Enter address manually". When it is on, the sheet shows these fields:

1. Address. A text field with the keyboard type for a URL. Address example: `192.168.1.20`.
2. Port. A number field.
3. Join key. A text field with six characters. The field does not change the case of the characters and does not correct them.
4. Your name. Default: the Navidrome user name.

A row from the list asks for the join key in a small dialog. The dialog has the join key field and the name field. Discovery never sends the key.

Button "Join" fills the width. It is disabled until the join key has six characters. While the join runs, the button shows the text "Joining…".

Errors (shown under the join key field, in the colour `error`). The texts come from the desktop mapping (`src/ui/shim/grouptexts.cpp`):

| Core error | Text |
|---|---|
| `WrongKey` | "The join key is not correct." |
| `HostFull` | "The group is full." |
| `HandshakeTimeout` | "The host did not answer in time." |
| `VersionMismatch` | "The host uses a version of the group protocol that this app does not support." |
| `HostBusy` | "The host is busy with another member. Try again in a moment." |
| `JoinClosed` | "The host does not accept new members." |
| `HostUnreachable` | "The host could not be reached. Check the address, the port, and the firewall of the host." |
| `HandshakeFailed` | "The connection to the host failed." |

Design: the local network permission (`ACCESS_LOCAL_NETWORK`, `ANDROID_ARCHITECTURE.md`, section 7.1) is asked before the first search.
If the user refuses, the sheet shows: "Allow nearby devices in the app settings to find groups." The manual entry stays available.

### 6.3 Group screen

A full screen. It opens from E1 (in a group), E2, or E3. It has no bottom bar and no mini player pill, like the full-screen player.

Top bar (48 dp, as in `ANDROID_DESIGN.md`, section 7.8):

- Left: back arrow.
- Centre: none. The title is in the header below.
- Right: none.

Header, from top to bottom:

1. Group name. The screen title, `headlineMedium`, one line, ellipsis at the end.
2. Meta line, `bodyMedium`, colour `on-surface-variant`: the role and the count, for example "Host · 3 members" or "Member · 3 members".
   When the device reconnects, the meta line shows "Reconnecting…" (section 6.6).
3. Mode. A row with the label "Mode" and the value of the mode (for example "Everyone controls"). The row is a button for the host (opens a menu of the two modes).
   For a member the row is not a button.

Sections, in this order:

1. **Members** (section title, `titleLarge`). The member list (section 6.4). For the host: the join key row (section 6.5 shows the rule).
2. **Suggestions** (section title). Shown in the mode "Host controls, others suggest" only, and only when the list is not empty. Section 14 asks whether to include this section in version 1.
3. **This device** (section title). Two rows:
   - "Mute" with a switch. Colour `primary` for the on state (the switch of Material 3).
   - "Audio offset" with a value in milliseconds ("+20 ms") and a step control of 5 ms. The range is -500 to 500 ms. A tap on the value resets it to 0.

At the bottom, full width, a button:

- For a member: "Leave group". The button is an outlined button.
- For the host: "End group". The button uses the colour `error` (section 11).

### 6.4 Member list

- Each row: a round avatar with the first letter of the name (40 dp, a colour role from section 11), the name (`bodyLarge`), and a second line
  (`bodyMedium`, colour `on-surface-variant`) with "Host" for the host and "You" for this device. A member with both labels shows "Host · You".
  The row height is 56 dp at least (Material default for a one-line item, two lines: 72 dp).
- The host has a more button on each row of a member. The button opens a menu with one item: "Remove". The item opens the dialog of section 6.5.
- A member cannot remove another member.
- A member that joined or left shows a short snackbar (section 6.6).
- The list has no empty state. The host is always in the list.

Verified in code: the host row has the id 0 (`GroupMember::member_id`, `types.rs`).

### 6.5 Join key and remove a member

Join key (host only). A row "Join key" with the six characters in a monospace style (`titleMedium`).
A button "Copy" copies the key. A snackbar "Join key copied" confirms the copy. The key is in memory for the time of the group only.

Remove a member:

- Dialog title: "Remove {name}?"
- Body: "The join key changes. The removed device cannot join with the old key."
- Buttons: "Remove" (colour `error`) and "Cancel".
- After the remove, a snackbar: "{name} was removed."

### 6.6 Leave, end, errors, and reconnect

Leave (member):

- A tap on "Leave group" closes the group screen at once. No dialog. The device pauses and its own queue returns.
- Snackbar: "You left the group."

End (host):

- A tap on "End group" opens a dialog.
- Dialog title: "End group". Body: "The group ends for everyone. All members leave the group." (desktop text, `LeaveGroupButton.qml`).
- Buttons: "End group" (colour `error`) and "Cancel".

Errors and states (the texts are short, one line each, shown in a snackbar unless the table says otherwise):

| Situation | Show | Text |
|---|---|---|
| Group ended by the host (member) | Dialog with one button "OK" | "The host ended the group." |
| Removed by the host (member) | Dialog with one button "OK" | "The host removed you from the group." |
| Connection lost, and the device gives up (member) | Dialog with "Join again" and "Close" | "The connection to the group was lost." |
| Reconnecting (member) | Banner under the top bar, with the Material loading indicator | "Reconnecting…" |
| Connected again (member) | Snackbar | "Connected to the group again." |
| Command refused | Snackbar | Section 6.6.1 |
| A member joined or left | Snackbar | "{name} joined the group." or "{name} left the group." |
| This device cannot play a song | Snackbar | "This device cannot play {title}. The group goes on." |
| Offline mode | Snackbar | "Groups are not available in offline mode." |

Design: "Join again" opens the join sheet with the same address, port, and join key. Section 14 asks whether to keep this button.

#### 6.6.1 Command refused texts

Verified in code: the texts come from `src/ui/shim/grouptexts.cpp`. The core answers with `CommandResult`.

| Result | Text |
|---|---|
| `NotAllowed` | "Only the host controls this group." |
| `ItemGone` | "The song is not in the queue any more." |
| `SuggestionGone` | "The suggestion is gone." |
| `NotOwner` | "You can withdraw only your own suggestions." |
| `Invalid` | "The group does not accept this command." |
| `LimitReached` | "The queue or the list of suggestions is full." |
| `NothingToPlay` | "The queue has nothing to play." |
| `WrongMode` | "Songs can be suggested only when the host controls the group." |
| `NotMember` | "You are not a member of the group." |
| `Stale` | "{name} changed the playback first." |
| `PlayWins` | "{name} pressed play at the same time." |
| `SeekTaken` | "{name} seeked at the same time." |

Design: the names in `Stale`, `PlayWins`, and `SeekTaken` come from the event `CommandRefused` (`winner_name`).
When the core gives no name, the text uses "Another member".

Reconnect (design): the banner stays until the device connects again or gives up. The banner has no button.

### 6.7 Group sheet for a device that is not in a group

This is the sheet of E1 when the device is not in a group. It has two rows:

- "Start a group" (opens section 6.1).
- "Join a group" (opens section 6.2).

The sheet does not show a text that explains groups.
In offline mode both rows are disabled, with the text "Not available in offline mode." under the rows.

## 7. Controls on the player and the Queue screen in a group

### 7.1 Full-screen player

The player keeps its layout (`ANDROID_DESIGN.md`, section 7.8). These changes apply in a group:

| Control | Member, mode "Host controls" | Member, mode "Everyone controls" | Host |
|---|---|---|---|
| Play or pause key | Disabled | Enabled | Enabled |
| Previous and next keys | Disabled | Enabled | Enabled |
| Seek (the progress line) | Disabled | Enabled | Enabled |
| Shuffle and repeat | Disabled | Enabled | Enabled |
| Heart (favourite) | Enabled | Enabled | Enabled |
| Format chip | Enabled | Enabled | Enabled |
| Queue position chip | Enabled | Enabled | Enabled |
| Output device chip | Enabled | Enabled | Enabled |
| Speed chip | Disabled, with the text "The group sets the speed." | Disabled, with the same text | Disabled, with the same text |
| Sleep timer chip | Enabled (guess) | Enabled (guess) | Enabled (guess) |
| Group chip (E2) | Shown | Shown | Shown |

Basis:

- The field `can_control` is false for a member in the mode "Host controls" (verified in code, `GroupState`).
- The speed is owned by the group (verified in code, section 3.2).
- The sleep timer row: Guess. Section 14 asks for a decision.

Disabled keys keep their size and their place. They use the disabled colours of Material 3 (section 11).
A tap on a disabled key shows a snackbar with the text of section 6.6.1 for the reason:
"Only the host controls this group." for the transport keys. The snackbar replaces the earlier snackbar.

### 7.2 Mini player pill

No change. The pill keeps its four keys. A tap on a key in a member of mode "Host controls" gives the snackbar of section 7.1.

### 7.3 Queue screen

The Queue screen keeps its order. These changes apply in a group:

- The line "Playing from ..." (`ANDROID_DESIGN.md`, section 7.7) is replaced by the banner of E3.
- The buttons "Shuffle" and "Save" stay in the same place. "Save" (save as playlist): Design. Section 14 asks whether it is allowed in a group.
- "Clear" sends the core command `GroupClear`. A dialog asks for the confirmation, as in the single-device queue.
- A drag handle sends `GroupMove`. A remove button sends `GroupRemove`. A tap on a row sends `GroupPlayItem`.
- In the mode "Host controls", a member sees the queue but cannot change it. The drag handles and the remove buttons are disabled.
  The song menu of a library song offers "Suggest song" instead of "Add to queue" (Design).
- A row of the queue has the text "Added by {name}" as the second line, with the artist.
  The favourite heart of the queue row is hidden in a group (verified in `OFFLINE_UI.md`, the rule of the favourite heart in a group).
  A song of the group has no library data on the other devices.

### 7.4 Library and detail screens

Library and detail screens keep their actions. In a group, these actions use the group queue (verified: `DESIGN.md`, section 6.14, for the desktop).
A tap on "Play" in a member of mode "Host controls" gives the snackbar of section 7.1.

## 8. States

| State | Screen | What shows |
|---|---|---|
| Not in a group | Player, Queue | No group chip, no banner, no group row. |
| Searching for groups | Join sheet | The list with the loading indicator. |
| No groups found | Join sheet | "No groups found" and the manual entry. |
| Starting | Start sheet | The button with the loading indicator. |
| Joining | Join sheet | The button "Joining…". The list is disabled. |
| Join failed | Join sheet | The error under the field. The sheet stays open. |
| Host | Group screen | "Host · N members", the join key, "End group". |
| Member | Group screen | "Member · N members", "Leave group". |
| Reconnecting (member) | Group screen, Queue, player | The banner "Reconnecting…". The player is paused. |
| Gave up (member) | Dialog | The error and the choice "Join again" or "Close". |
| Ended (member) | Dialog | "The host ended the group." The own queue returns. |
| Offline | Sheets, group chip | The texts of section 7.1 and 6.7. |

The group state comes from the core as a full state object, sent after each change (`Update::Group`). The screens read the state and do not keep a copy.
Verified in code: the core sends the state again after each change, even when nothing changed, when the device asks for it (`Command::GroupResend`).

## 9. Labels

Use these texts. The texts are short. Do not add permanent text that explains a control.

| Context | Text |
|---|---|
| Entry (player overflow sheet) | "Group" |
| Entry (player overflow sheet, in a group) | "Group" |
| Chip | "Group" with the group name |
| Start sheet title | "Start a group" |
| Start sheet, fields | "Group name", "Your name", "Mode" |
| Start sheet, button | "Start" |
| Mode 1 | "Everyone controls" |
| Mode 2 | "Host controls, others suggest" |
| Join sheet title | "Join a group" |
| Join sheet, list header | "Groups on this network" |
| Join sheet, manual | "Enter address manually" |
| Join sheet, fields | "Address", "Port", "Join key", "Your name" |
| Join sheet, button | "Join" |
| Join key dialog | "Join key" |
| Group screen, roles | "Host", "Member", "You" |
| Group screen, meta | "{role} · {n} members" (plural form) |
| Group screen, sections | "Members", "Suggestions", "This device" |
| Group screen, device rows | "Mute", "Audio offset" |
| Group screen, buttons | "Leave group", "End group" |
| Join key row | "Join key", "Copy" |
| Remove dialog | "Remove {name}?", "Remove", "Cancel" |
| End dialog | "End group", "The group ends for everyone. All members leave the group." |
| Banner | "Reconnecting…" |
| Snackbar | "Connected to the group again." |
| Snackbar | "{name} joined the group." |
| Snackbar | "{name} left the group." |
| Snackbar | "You left the group." |
| Snackbar | "Join key copied" |
| Offline | "Not available in offline mode" |
| Speed chip, disabled | "The group sets the speed." |

Do not use the words "Listen together" in the user interface of Android (section 14 asks to confirm this).
The desktop app uses "Listen together" as the page title. Android uses "Group" (design).

## 10. Dimensions (dp)

The values come from `ANDROID_DESIGN.md`, section 4, when that section gives them. The other values are design values and Material 3 defaults.

| Item | Value | Basis |
|---|---|---|
| Start and join sheet, side padding | 24 dp | Screen side margin (`ANDROID_DESIGN.md`) |
| Sheet top corners | 28 dp | Material 3 default (guess for this app) |
| Sheet drag handle | 32 dp wide, 4 dp high | Material 3 default |
| Text field height | 56 dp | Material 3 default |
| Button height | 56 dp, full width | Design |
| Button gap between two buttons | 8 dp | Design |
| Group screen top bar | 48 dp | Player top bar (`ANDROID_DESIGN.md`) |
| Group screen side margin | 24 dp | Screen side margin (`ANDROID_DESIGN.md`) |
| Section title gap above | 24 dp | Design |
| Member row, one line | 56 dp min | Material 3 default |
| Member row, two lines | 72 dp min | Material 3 default |
| Member avatar | 40 dp, round | Same size as the cover of the mini player (`ANDROID_DESIGN.md`) |
| Member avatar text | `titleMedium` | Design |
| Reconnect banner | 40 dp high | Design |
| Chip (group chip) | 32 dp high, 8 dp gap | `ANDROID_DESIGN.md`, section 4 |
| Snackbar | Material 3 default, bottom of the screen, above the pill when the pill shows | Design |
| Touch target | 48 dp at least | `ANDROID_DESIGN.md`, section 4 |
| Audio offset step | 5 ms | Design |
| Audio offset range | -500 to 500 ms | Verified in code (`GroupSetLatencyOffset`) |
| Join key length | 6 characters | Verified in code (`join_key.rs`) |
| Group name length | 250 UTF-16 units at most | Verified in code (`DESIGN.md`, section 6.3) |

## 11. Colour roles

The colours follow the Material 3 roles of the active colour scheme (`ANDROID_DESIGN.md`, section 6).
Do not use a fixed colour value for a role.

| Use | Role | Basis |
|---|---|---|
| Group chip background | `secondary-container`, text `on-secondary-container` | Design |
| Selected mode in the start sheet | `primary-container`, text `on-primary-container` | Same as the selected source of `ANDROID_DESIGN.md`, section 7.11 |
| Current queue item | `primary-container` | `ANDROID_DESIGN.md`, section 7.7 |
| Member avatar | `tertiary-container`, text `on-tertiary-container` | Design. Member colours are not from the data. |
| Host label | `primary` text on the row | Design. The label text shows the role, so the colour is not the only sign. |
| Reconnect banner | `tertiary-container`, text `on-tertiary-container` | Design |
| Errors under a field | `error` | Material 3 role |
| Destructive button (End group, Remove) | `error` fill, `on-error` text | Material 3 role |
| Snackbar | `inverse-surface`, text `inverse-on-surface` | Material 3 default |
| Disabled key or row | `on-surface` at 38 percent | Material 3 default for disabled content |
| Mute switch on state | `primary` | Material 3 default |

Contrast rule (`ANDROID_DESIGN.md`, section 6): every text and icon on its background shall reach 4.5:1.
Every new pair in this table shall pass for all three colour sources and for pure black in dark mode.
Add the new pairs to the contrast test (`ColorSchemesContrastTest` and `ContrastRuleTest`) before the screens are built.
Disabled content does not have a contrast rule. Do not use disabled content for a message that the user must read.

## 12. Motion

- Use the motion scheme of the app (`MotionScheme.expressive()` in `ui/theme/Motion.kt`). Do not write custom timings for the sheets.
- The sheets use the default bottom sheet motion.
- A member row that joins or leaves fades and changes its height with the default list motion.
- The reconnect banner slides in from the top and out at the top. Use the default motion of the app.
- The Material loading indicator is the only indicator for "Starting", "Joining", and "Reconnecting…".
- Respect the system setting that removes animations (`ANDROID_DESIGN.md`, section 8).
  With that setting the banner appears and disappears without motion. The loading indicator stays, because it is the state of the work.
- The progress line of the player does not change in a group, except that it stops when the device pauses to follow the host (section 3.6).

## 13. Accessibility

- Every control has a touch target of 48 dp at least. The group chip has a touch target of 48 dp in height, even though it draws 32 dp.
- Each member row reads as one item: the name, the role, and "You" when it applies.
- The reconnect banner and the snackbars use a polite live region. A command refusal uses the same region.
  A dialog with an error uses the alert role.
- The join key field: show the characters as typed. Do not correct or capitalise them. Use the keyboard for a password-like text
  without suggestions. Read the six characters one by one with TalkBack (the content description says "Join key, 6 characters").
- Mode, host, and mute do not depend on colour alone. Each has a text label and an icon or a switch state.
- Font scale up to 200 percent: member names wrap to two lines. The group name wraps to two lines on the group screen and the chip shows one line with an ellipsis.
- Reduced motion: section 12.
- Every new colour pair passes the contrast rule (section 11).

## 14. Open questions for the user

These decisions are not in the code. Answer them before the screens are built.

1. **Scope.** Is group listening version 2? If yes, the table of section 1 of `ANDROID_DESIGN.md` needs a change.
2. **Name.** Use "Group" in the app, or "Listen together" as on the desktop?
3. **Entry points.** Are E1, E2, and E3 enough? Or does the user want a row in the More menu of the bottom bar?
4. **Suggestions.** Include the mode "Host controls, others suggest" and the suggestions section in version 1?
5. **Port.** Use an automatic port only, or add a port field under "Advanced" in the start and join sheets?
6. **Audio offset.** Include the audio offset in version 1? The range is -500 to 500 ms. Each device sets its own offset.
7. **Mute.** Include the mute of this device in version 1?
8. **Sleep timer in a group.** Does the sleep timer stop the playback of this device only, or end the group? (Design: this device only.)
9. **Speed in a group.** Lock the speed chip (design), or hide it?
10. **Save queue as playlist in a group.** Allow it, or hide it?
11. **Favourite heart on a group song.** The queue hides the heart. Does the player heart still work for a group song?
12. **Gave up after 60 s.** Show "Join again", or only "Close"? A new join needs the join key, so "Join again" needs the key to stay in memory for the session.
13. **Group events.** Show them as snackbars only (design), or also as notifications? Notifications need the `Notifier`, which is not in version 1.
14. **Host in the background.** A phone that hosts must run with the screen off. Does the playback service keep the host running? Guess: it needs a foreground service and a notification. The design needs a decision here.
15. **Local network.** Ask for the permission `ACCESS_LOCAL_NETWORK` when the user opens the join sheet (design), or at the first start of a group?
16. **Battery.** The multicast lock is held only while the join sheet searches (`RUST_PLAN.md`). Confirm this rule.
17. **Sync on Android.** The sync goal is about 20 ms (`DESIGN.md`, section 6.1). No Android device test exists (`RUST_PLAN.md`, milestone A3). Do the screens wait for that test?
18. **Join key display.** Show the key as six characters, or as two groups of three? (Design: six characters, in a monospace style.)
19. **Member avatar colours.** Use the three roles of section 11 for every member (design), or one colour for all members?

## 15. Core and UniFFI work needed

These items are needed before the screens of this document can work. The list follows the table of section 4.

1. Expose the group commands in `CoreHandle`. Add one method for each `Command::Group*` variant that the screens use. Map the mode, the role, and the errors to UniFFI types.
2. Forward `Update::Group`, `Update::GroupEvent`, `Update::GroupsFound`, and `Update::Notice` in `CoreHandle.start`. Today the `_ => {}` arm drops them.
3. Add a UniFFI view of `GroupState`, `GroupMember`, `GroupQueueItem`, `GroupSuggestion`, and `GroupSong`.
   `GroupSuggest` takes a `Song`. Export the song type or a view of it.
4. Set `Platform.group` in `rust/crates/flutterplay-android/src/handle.rs`. It needs a clock on `CLOCK_MONOTONIC_RAW`, a publisher, and a browser.
5. Implement the discovery publisher and browser on `NsdManager`, behind the core traits (`RUST_PLAN.md`).
6. Confirm the group transport for Android. Verified in code: `flutterplay-group` has the transport link. Not verified: an Android build of the transport and the TLS and socket rules on Android.
7. Confirm that the player trait gives an exact position and small speed changes. The decision is in `RUST_PLAN.md` (Media3 or a Rust audio path, milestone A3).
8. Check how the core routes the queue commands in a group. The desktop routes them in its glue (`DESIGN.md`, section 6.14). The core `Command` enum has no separate "Add" for a group. Verify before the UniFFI methods are named.
9. Add the group texts to the Android string resources. The core sends codes and parameters only (`RUST_PLAN.md`).
10. Add the new colour pairs of section 11 to the contrast tests.
11. Test a real group with two Android devices and one desktop device. No test ran on two machines with a real network (`ROADMAP.md`).
