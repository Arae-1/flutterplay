// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for internet radio stations in `CoreHandle`.

use flutterplay_testserver::{FakeServerOptions, StateUpdate};

use crate::notices::{FailureReason, NoticeView};
use crate::test_support::{Fixture, block_on, wait_for};

#[test]
fn radio_stations_crud_and_play_work_end_to_end() {
    let fixture = Fixture::start(FakeServerOptions::default());

    let initial = block_on(fixture.handle.radio_stations()).expect("initial radio stations");
    assert!(initial.is_empty());

    // Invalid input emits validation notices without calling the server.
    fixture.handle.create_radio_station(
        "Radio".to_owned(),
        "ftp://radio.example/live".to_owned(),
        String::new(),
    );
    wait_for("invalid stream input notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::RadioInputInvalid)
    });

    fixture.handle.create_radio_station(
        "Radio".to_owned(),
        "http://radio.example/live".to_owned(),
        "ftp://radio.example".to_owned(),
    );
    wait_for("invalid homepage notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::RadioHomePageInvalid)
    });

    // Create a station.
    fixture.handle.create_radio_station(
        "  Radio One ".to_owned(),
        "http://radio.example/live".to_owned(),
        "https://radio.example".to_owned(),
    );
    wait_for("radio station created notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::RadioStationCreated)
    });
    assert!(
        fixture.collector.has_radio_stations_changed(),
        "expected RadioStationsChanged update"
    );

    let list = block_on(fixture.handle.radio_stations()).expect("stations after create");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Radio One");
    assert_eq!(list[0].stream_url, "http://radio.example/live");
    assert_eq!(list[0].home_page_url, "https://radio.example");
    let station_id = list[0].id.clone();

    // Update the station.
    fixture.handle.update_radio_station(
        station_id.clone(),
        "Radio Two".to_owned(),
        "https://radio.example/hd".to_owned(),
        String::new(),
    );
    wait_for("radio station updated notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::RadioStationUpdated)
    });
    let updated = block_on(fixture.handle.radio_stations()).expect("stations after update");
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].name, "Radio Two");
    assert_eq!(updated[0].stream_url, "https://radio.example/hd");
    assert_eq!(updated[0].home_page_url, "");

    // Play the station.
    fixture.handle.play_radio(
        station_id.clone(),
        "Radio Two".to_owned(),
        "https://radio.example/hd".to_owned(),
        String::new(),
    );
    wait_for("radio station in queue", || {
        fixture.collector.queue_song_ids() == vec![station_id.as_str()]
    });

    // Delete the station.
    fixture.handle.delete_radio_station(station_id.clone());
    wait_for("radio station deleted notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::RadioStationDeleted)
    });
    let after_delete = block_on(fixture.handle.radio_stations()).expect("stations after delete");
    assert!(after_delete.is_empty());

    // Failing radio request emits RadioStationFailed notice.
    fixture
        .runtime
        .block_on(fixture.server.set_state(&StateUpdate {
            failing_endpoint: Some("deleteInternetRadioStation".to_owned()),
            ..StateUpdate::default()
        }))
        .expect("set state");
    fixture.handle.delete_radio_station(station_id);
    wait_for("radio station failed notice", || {
        fixture.collector.notices().iter().any(|n| {
            matches!(
                n,
                NoticeView::RadioStationFailed {
                    reason: FailureReason::Refused
                }
            )
        })
    });
}
