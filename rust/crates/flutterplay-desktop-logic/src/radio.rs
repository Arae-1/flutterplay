//! The rules of `RadioStations` (the internet radio stations on the server) that need no Qt. It is the Rust port of the rules of the
//! C++ class `RadioStations` (`src/ui/glue/radiostations.cpp`).
//!
//! The roles of a row are the properties of the C++ value `InternetRadioStation`. The checks of the user input run before a write
//! goes to the core. A failed check shows its text at once, as the C++ class does.

use flutterplay_core::normalized_http_url;
use flutterplay_types::InternetRadioStation;

/// The first role of a row. It is the first property of `InternetRadioStation` (Qt::UserRole).
pub const FIRST_ROLE: i32 = 256;

/// The roles of a row, in the order of the properties of `InternetRadioStation`.
pub const ROLE_NAMES: [&str; 5] = ["id", "name", "streamUrl", "homePageUrl", "coverArtId"];

/// The names of all roles of a row, with their numbers.
pub fn role_names() -> impl Iterator<Item = (i32, &'static str)> {
    ROLE_NAMES
        .iter()
        .enumerate()
        .map(|(position, name)| (FIRST_ROLE + position as i32, *name))
}

/// The text of a role of a row. None for a role that the row does not have.
pub fn station_text(station: &InternetRadioStation, role: i32) -> Option<&str> {
    let position = usize::try_from(role - FIRST_ROLE).ok()?;
    Some(match *ROLE_NAMES.get(position)? {
        "id" => &station.id,
        "name" => &station.name,
        "streamUrl" => &station.stream_url,
        "homePageUrl" => &station.home_page_url,
        _ => &station.cover_art_id,
    })
}

/// True when the address uses the http or https scheme and has a host.
pub fn is_valid_stream_url(url: &str) -> bool {
    !normalized_http_url(url).is_empty()
}

/// The reason that the user input of a station is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    /// The name or the stream address is missing or not valid.
    NameOrStream,
    /// The home page address is not valid. It is optional, but it must be valid when it is not empty.
    HomePage,
}

/// The checks of the input that the user gives for a station. The name and the stream address are needed.
pub fn check_input(name: &str, stream_url: &str, home_page_url: &str) -> Result<(), InputError> {
    if name.trim().is_empty() || !is_valid_stream_url(stream_url) {
        return Err(InputError::NameOrStream);
    }
    if !home_page_url.trim().is_empty() && !is_valid_stream_url(home_page_url) {
        return Err(InputError::HomePage);
    }
    Ok(())
}

/// The rows of the stations with one id, from the last row to the first. The object removes them in this order.
pub fn rows_of_station(stations: &[InternetRadioStation], id: &str) -> Vec<usize> {
    (0..stations.len())
        .rev()
        .filter(|&row| stations[row].id == id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(id: &str) -> InternetRadioStation {
        InternetRadioStation {
            id: id.to_owned(),
            name: format!("name {id}"),
            stream_url: "https://jazz.example/live".to_owned(),
            home_page_url: "https://jazz.example".to_owned(),
            cover_art_id: "rc1".to_owned(),
        }
    }

    #[test]
    fn the_roles_are_the_properties_of_a_station_in_their_order() {
        let names: Vec<_> = role_names().collect();
        assert_eq!(
            names,
            vec![
                (256, "id"),
                (257, "name"),
                (258, "streamUrl"),
                (259, "homePageUrl"),
                (260, "coverArtId"),
            ]
        );
    }

    #[test]
    fn a_row_gives_the_text_of_each_role() {
        let item = station("r1");
        assert_eq!(station_text(&item, 256), Some("r1"));
        assert_eq!(station_text(&item, 257), Some("name r1"));
        assert_eq!(station_text(&item, 258), Some("https://jazz.example/live"));
        assert_eq!(station_text(&item, 259), Some("https://jazz.example"));
        assert_eq!(station_text(&item, 260), Some("rc1"));
        assert_eq!(station_text(&item, 261), None);
        assert_eq!(station_text(&item, 255), None);
    }

    #[test]
    fn only_http_and_https_addresses_with_a_host_are_valid() {
        assert!(is_valid_stream_url("https://radio.example/live"));
        assert!(is_valid_stream_url("http://127.0.0.1:8000/stream"));
        assert!(!is_valid_stream_url("ftp://radio.example/live"));
        assert!(!is_valid_stream_url("file:///tmp/audio.mp3"));
        assert!(!is_valid_stream_url("http://"));
        assert!(!is_valid_stream_url(""));
    }

    #[test]
    fn the_input_needs_a_name_and_a_stream_address() {
        assert_eq!(
            check_input("  ", "https://ok.example/stream", ""),
            Err(InputError::NameOrStream)
        );
        assert_eq!(
            check_input("Radio", "file:///tmp/stream.wav", ""),
            Err(InputError::NameOrStream)
        );
        assert_eq!(check_input("Radio", "", ""), Err(InputError::NameOrStream));
        assert_eq!(
            check_input("Radio", "https://ok.example/stream", ""),
            Ok(())
        );
    }

    #[test]
    fn a_home_page_is_optional_but_must_be_valid_when_it_is_given() {
        assert_eq!(
            check_input("Radio", "https://ok.example/stream", "javascript:alert(1)"),
            Err(InputError::HomePage)
        );
        assert_eq!(
            check_input(
                "Radio",
                "https://ok.example/stream",
                "  https://ok.example  "
            ),
            Ok(())
        );
        assert_eq!(
            check_input("Radio", "https://ok.example/stream", "   "),
            Ok(())
        );
    }

    #[test]
    fn the_rows_of_a_station_are_removed_from_the_last_row() {
        let list = vec![station("a"), station("b"), station("a")];
        assert_eq!(rows_of_station(&list, "a"), vec![2, 0]);
        assert!(rows_of_station(&list, "zz").is_empty());
    }
}
