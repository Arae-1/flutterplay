//! The state of the dynamic colours (the Rust port of the state of the C++ class `DynamicTheme`, `src/ui/glue/dynamictheme.cpp`).
//!
//! The colours come from the cover of the song that plays. The state keeps the palette of the cover, the palettes of the covers that
//! were calculated (a palette stays for each cover key), and the scheme (light or dark). Each method returns a `Step`: the Qt side
//! applies the scheme on `Step::Changed`, and it starts the fetch of a cover on `Step::Fetch`.
//!
//! The calculation of the source colour of an image is in the Qt side (it decodes the image). The palette from the source colour is
//! in the crate `flutterplay_theme`. The colour scheme file and the palette of the application are written by the Qt side too. This module has no Qt types, so `cargo test` runs it.

use flutterplay_theme::Palette;
use flutterplay_theme::palette_from_source;

/// The sides of the cover files that the state looks for, in this order, before it asks the core for a cover.
pub const LOOKUP_SIZES: [i32; 5] = [128, 64, 256, 512, 1024];
/// The size of the cover that the state asks the core for, when no file of the cover exists.
pub const REQUEST_SIZE: i32 = 128;
/// The number of palettes that the state keeps. The least recently used palette goes out first.
const CACHE_CAPACITY: usize = 64;

/// What the Qt side does after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Nothing changed.
    None,
    /// The palette or the scheme changed. The Qt side applies the scheme (or gives the system colours back) and emits `changed`.
    Changed,
    /// The cover of a new key is not in the cache. The Qt side fetches the cover and calculates the source colour for `request`.
    Fetch { key: String, request: u64 },
}

/// The state of the object.
#[derive(Debug, Clone, PartialEq)]
pub struct DynamicThemeState {
    /// The setting "dynamicTheme" of the user.
    option: bool,
    /// The cover key of the song that plays. None when there is no song or no cover key.
    song_cover: Option<String>,
    /// The cover key of the palette in use or of the request that runs. None when the state follows no cover.
    key: Option<String>,
    /// The number of the last request. The module drops an answer of an older request.
    request: u64,
    /// The palette in use. None while the colours of the system are in use.
    palette: Option<Palette>,
    /// The palettes by cover key, the least recently used first. A cover without clear colours has `None` as its palette.
    cache: Vec<(String, Option<Palette>)>,
    /// The number of palettes that the state calculated since it started. A palette from the cache does not count.
    calculations: i32,
    /// The scheme that the user chose. None follows the system.
    scheme_override: Option<bool>,
    /// True while the dark scheme is in use.
    dark: bool,
    /// True when the system uses the dark scheme.
    system_dark: bool,
}

impl DynamicThemeState {
    /// The state at the start. The scheme follows the system, which is dark or light as the argument says.
    pub fn new(system_dark: bool) -> Self {
        Self {
            option: false,
            song_cover: None,
            key: None,
            request: 0,
            palette: None,
            cache: Vec::new(),
            calculations: 0,
            scheme_override: None,
            dark: system_dark,
            system_dark,
        }
    }

    /// True while the colours of a cover are in use.
    pub fn active(&self) -> bool {
        self.palette.is_some()
    }

    /// True while the dark scheme is in use.
    pub fn dark(&self) -> bool {
        self.dark
    }

    /// The number of calculated palettes.
    pub fn calculations(&self) -> i32 {
        self.calculations
    }

    /// The window background of the scheme in use, as 0xAARRGGBB. None while the system colours are in use.
    pub fn window_background(&self) -> Option<u32> {
        self.scheme().map(|scheme| scheme.window.background)
    }

    /// The selection background of the scheme in use, as 0xAARRGGBB. None while the system colours are in use.
    pub fn selection_background(&self) -> Option<u32> {
        self.scheme().map(|scheme| scheme.selection.background)
    }

    /// The palette in use, for the Qt side (it writes the scheme).
    pub fn palette(&self) -> Option<&Palette> {
        self.palette.as_ref()
    }

    /// The setting of the user changed.
    pub fn set_option(&mut self, option: bool) -> Step {
        self.option = option;
        self.refresh()
    }

    /// The song that plays changed, or it has another cover key. `None` means no song or no cover key.
    pub fn set_song_cover(&mut self, cover: Option<String>) -> Step {
        self.song_cover = cover.filter(|key| !key.is_empty());
        self.refresh()
    }

    /// The library of the server changed. The palettes of the old server are gone. The module looks up the cover of the song again.
    pub fn library_changed(&mut self) -> Step {
        self.cache.clear();
        self.key = None;
        self.refresh()
    }

    /// The user chose a scheme (`Some`), or the system chooses again (`None`).
    pub fn set_scheme_override(&mut self, dark: Option<bool>) -> Step {
        self.scheme_override = dark;
        self.follow_system()
    }

    /// The system changed its scheme.
    pub fn set_system_dark(&mut self, dark: bool) -> Step {
        self.system_dark = dark;
        self.follow_system()
    }

    /// The Qt side starts a calculation. The count goes up when the source colour is about to be calculated.
    pub fn begin_calculation(&mut self) {
        self.calculations += 1;
    }

    /// The cover of a request is not there (the server does not answer, or the app is offline). A later song tries again.
    pub fn cover_unavailable(&mut self, request: u64) -> Step {
        if request != self.request {
            return Step::None;
        }
        self.key = None;
        self.set_palette(None)
    }

    /// The Qt side calculated the source colour of a cover (`None`: the image has no clear colour). The palette stays in the cache for the key.
    /// The palette is in use when the request is the last one.
    pub fn calculated(&mut self, key: &str, request: u64, source: Option<u32>) -> Step {
        let palette = source.and_then(palette_from_source);
        self.remember(key, palette);
        if request == self.request {
            self.set_palette(palette)
        } else {
            Step::None
        }
    }

    /// The scheme in use: the light or the dark one, as `dark` says.
    pub fn scheme(&self) -> Option<&flutterplay_theme::Scheme> {
        self.palette.as_ref().map(|palette| {
            if self.dark {
                &palette.dark
            } else {
                &palette.light
            }
        })
    }

    /// Compare the wanted cover with the cover of the palette, and start a new calculation when the cover is another one.
    fn refresh(&mut self) -> Step {
        let Some(key) = self.song_cover.clone().filter(|_| self.option) else {
            self.key = None;
            self.request += 1;
            return self.set_palette(None);
        };
        if self.key.as_deref() == Some(key.as_str()) {
            return Step::None;
        }
        self.key = Some(key.clone());
        self.request += 1;
        if let Some(palette) = self.lookup(&key) {
            return self.set_palette(palette);
        }
        Step::Fetch {
            key,
            request: self.request,
        }
    }

    /// The dark or light scheme follows the choice of the user, and then the system.
    fn follow_system(&mut self) -> Step {
        let now = self.scheme_override.unwrap_or(self.system_dark);
        if now == self.dark {
            return Step::None;
        }
        self.dark = now;
        if self.palette.is_some() {
            Step::Changed
        } else {
            Step::None
        }
    }

    /// Set the palette in use. A palette that is the same as the one in use changes nothing.
    fn set_palette(&mut self, palette: Option<Palette>) -> Step {
        if self.palette == palette {
            return Step::None;
        }
        self.palette = palette;
        Step::Changed
    }

    /// The palette of a key from the cache, and the key becomes the newest entry. `None` means that the cache has no entry.
    fn lookup(&mut self, key: &str) -> Option<Option<Palette>> {
        let index = self.cache.iter().position(|(known, _)| known == key)?;
        let entry = self.cache.remove(index);
        let palette = entry.1;
        self.cache.push(entry);
        Some(palette)
    }

    fn remember(&mut self, key: &str, palette: Option<Palette>) {
        self.cache.retain(|(known, _)| known != key);
        self.cache.push((key.to_owned(), palette));
        if self.cache.len() > CACHE_CAPACITY {
            self.cache.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(key: &str) -> Option<String> {
        Some(key.to_owned())
    }

    /// A state that is on and has a cover of the key "a".
    fn on_with_cover(key: &str) -> (DynamicThemeState, u64) {
        let mut state = DynamicThemeState::new(false);
        state.set_option(true);
        let step = state.set_song_cover(cover(key));
        let Step::Fetch { request, .. } = step else {
            panic!("a fetch starts: {step:?}");
        };
        (state, request)
    }

    #[test]
    fn the_default_state_is_inactive_and_has_no_calculation() {
        let state = DynamicThemeState::new(true);
        assert!(!state.active());
        assert!(state.dark());
        assert_eq!(state.calculations(), 0);
        assert_eq!(state.window_background(), None);
    }

    #[test]
    fn a_cover_fetches_and_then_the_palette_is_in_use() {
        let (mut state, request) = on_with_cover("al-1");
        state.begin_calculation();
        assert_eq!(
            state.calculated("al-1", request, Some(0xFFC83228)),
            Step::Changed
        );
        assert!(state.active());
        assert_eq!(state.calculations(), 1);
        assert!(state.window_background().is_some());
    }

    #[test]
    fn the_setting_off_gives_the_system_colours_back() {
        let (mut state, request) = on_with_cover("al-1");
        state.calculated("al-1", request, Some(0xFFC83228));
        assert_eq!(state.set_option(false), Step::Changed);
        assert!(!state.active());
        assert_eq!(state.set_song_cover(cover("al-1")), Step::None);
    }

    #[test]
    fn a_cover_of_the_cache_costs_no_fetch_and_no_calculation() {
        let (mut state, request) = on_with_cover("al-1");
        state.calculated("al-1", request, Some(0xFFC83228));
        state.set_song_cover(None);
        let step = state.set_song_cover(cover("al-1"));
        assert_eq!(step, Step::Changed);
        assert_eq!(state.calculations(), 0);
    }

    #[test]
    fn the_same_cover_starts_nothing() {
        let (mut state, request) = on_with_cover("al-1");
        state.calculated("al-1", request, Some(0xFFC83228));
        assert_eq!(state.set_song_cover(cover("al-1")), Step::None);
    }

    #[test]
    fn an_answer_of_an_old_request_is_kept_in_the_cache_and_not_applied() {
        let (mut state, old) = on_with_cover("al-1");
        state.set_song_cover(cover("al-2"));
        assert_eq!(state.calculated("al-1", old, Some(0xFFC83228)), Step::None);
        assert!(!state.active());
        // The palette of the old cover is in the cache.
        assert_eq!(state.set_song_cover(cover("al-1")), Step::Changed);
        assert!(state.active());
    }

    #[test]
    fn a_grey_or_broken_cover_gives_no_colours() {
        let (mut state, request) = on_with_cover("grey");
        assert_eq!(state.calculated("grey", request, None), Step::None);
        assert!(!state.active());
        let (mut state, request) = on_with_cover("broken");
        assert_eq!(state.cover_unavailable(request), Step::None);
        assert!(!state.active());
    }

    #[test]
    fn an_unavailable_cover_of_the_last_request_clears_the_key_so_a_later_song_tries_again() {
        let (mut state, request) = on_with_cover("al-1");
        state.cover_unavailable(request);
        assert!(matches!(
            state.set_song_cover(cover("al-1")),
            Step::Fetch { .. }
        ));
    }

    #[test]
    fn the_scheme_follows_the_user_and_then_the_system() {
        let (mut state, request) = on_with_cover("al-1");
        state.calculated("al-1", request, Some(0xFFC83228));
        let light = state.window_background();
        assert_eq!(state.set_scheme_override(Some(false)), Step::None);
        assert_eq!(state.set_scheme_override(Some(true)), Step::Changed);
        assert!(state.dark());
        assert_ne!(state.window_background(), light);
        assert_eq!(state.set_scheme_override(None), Step::Changed);
        assert!(!state.dark());
    }

    #[test]
    fn a_scheme_change_without_a_palette_changes_nothing_visible() {
        let mut state = DynamicThemeState::new(false);
        assert_eq!(state.set_scheme_override(Some(true)), Step::None);
        assert!(state.dark());
    }

    #[test]
    fn the_library_change_forgets_the_palettes_and_fetches_the_cover_again() {
        let (mut state, request) = on_with_cover("al-1");
        state.calculated("al-1", request, Some(0xFFC83228));
        // The palette stays in use until the new calculation ends, as in the C++ class.
        let step = state.library_changed();
        assert!(matches!(step, Step::Fetch { .. }), "{step:?}");
        assert!(state.active());
    }

    #[test]
    fn the_palette_cache_is_bounded() {
        let (mut state, _) = on_with_cover("k0");
        for index in 0..70 {
            let key = format!("k{index}");
            state.set_song_cover(cover(&key));
            state.calculated(&key, state.request, Some(0xFF000000 | index));
        }
        assert!(state.cache.len() <= CACHE_CAPACITY);
    }
}
