//! `StreamFormat`, the object of the texts about an audio stream. It is the Rust port of the C++ class `StreamFormat`
//! (`src/ui/glue/streamformat.h`).
//!
//! The object has no state. The rules are in `flutterplay_desktop_logic::stream_format`. This file gives the words of the rules: each
//! word is a shim call (`src/ui/shim/listtexts.cpp`), and the fields of the gadgets `Song` and `StreamInfo` are shim getters
//! (`src/ui/shim/streamformat.h`). The C++ class has static invokables. The Rust object has instance invokables (the QML singleton calls them on the instance).

use cxx_qt_lib::QString;
use flutterplay_desktop_logic::stream_format::{self, Words};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The gadgets of the C++ core. Opaque: the fields are read through the shim getters below.
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/recordsdata.h");
        type Song;
        include!("ui/shim/streaminfo.h");
        type StreamInfo;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/listtexts.h");
        /// The translated text of a part of a stream text. See the numbers in the desktop crate (stream_format.rs, `Part`).
        #[rust_name = "stream_text"]
        fn streamText(id: u8, number: i32, detail: &QString) -> QString;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/streamformat.h");
        #[rust_name = "song_suffix"]
        fn songSuffix(song: &Song) -> QString;
        #[rust_name = "song_bit_rate"]
        fn songBitRate(song: &Song) -> i32;
        #[rust_name = "stream_codec"]
        fn streamCodec(info: &StreamInfo) -> QString;
        #[rust_name = "stream_bit_rate"]
        fn streamBitRate(info: &StreamInfo) -> i32;
        #[rust_name = "stream_sample_rate"]
        fn streamSampleRate(info: &StreamInfo) -> i32;
        #[rust_name = "stream_channels"]
        fn streamChannels(info: &StreamInfo) -> i32;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type StreamFormat = super::StreamFormatRust;

        /// "128 kbps". Empty when `kbps` is 0 or less.
        #[qinvokable]
        fn bit_rate(self: &StreamFormat, kbps: i32) -> QString;
        /// "mono", "stereo", or "6 channels". Empty when `count` is 0 or less.
        #[qinvokable]
        fn channels(self: &StreamFormat, count: i32) -> QString;
        /// "44.1 kHz" or "48 kHz". Empty when `hertz` is 0 or less.
        #[qinvokable]
        fn sample_rate(self: &StreamFormat, hertz: i32) -> QString;
        /// The display name of a codec name of mpv, for example "Opus" for "opus". Empty when `codec` is empty.
        #[qinvokable]
        fn codec(self: &StreamFormat, codec: &QString) -> QString;
        /// The stream that the server gave: the file suffix and the bit rate of the song record, for example "FLAC 1000 kbps".
        #[qinvokable]
        fn source(self: &StreamFormat, song: &Song) -> QString;
        /// The stream that plays: for example "Opus 128 kbps, 48 kHz, stereo". Only the known values are in the text.
        #[qinvokable]
        fn playing(self: &StreamFormat, info: &StreamInfo) -> QString;
    }
}

pub use ffi::StreamFormat;

/// The state of `StreamFormat`: none.
#[derive(Default)]
pub struct StreamFormatRust;

/// The words of the rules, from the shim. The numbers are those of `ffi::stream_text`.
struct ShimWords;

impl Words for ShimWords {
    fn bit_rate(&self, kbps: i32) -> String {
        ffi::stream_text(0, kbps, &QString::default()).to_string()
    }

    fn mono(&self) -> String {
        ffi::stream_text(1, 0, &QString::default()).to_string()
    }

    fn stereo(&self) -> String {
        ffi::stream_text(2, 0, &QString::default()).to_string()
    }

    fn channels(&self, count: i32) -> String {
        ffi::stream_text(3, count, &QString::default()).to_string()
    }

    fn kilohertz(&self, number: &str) -> String {
        ffi::stream_text(4, 0, &QString::from(number)).to_string()
    }
}

impl StreamFormat {
    fn bit_rate(&self, kbps: i32) -> QString {
        QString::from(stream_format::bit_rate(&ShimWords, kbps).as_str())
    }

    fn channels(&self, count: i32) -> QString {
        QString::from(stream_format::channels(&ShimWords, count).as_str())
    }

    fn sample_rate(&self, hertz: i32) -> QString {
        QString::from(stream_format::sample_rate(&ShimWords, hertz).as_str())
    }

    fn codec(&self, codec: &QString) -> QString {
        QString::from(stream_format::codec(&codec.to_string()).as_str())
    }

    fn source(&self, song: &ffi::Song) -> QString {
        let suffix = ffi::song_suffix(song).to_string();
        let text = stream_format::source(&ShimWords, &suffix, ffi::song_bit_rate(song));
        QString::from(text.as_str())
    }

    fn playing(&self, info: &ffi::StreamInfo) -> QString {
        let text = stream_format::playing(
            &ShimWords,
            &ffi::stream_codec(info).to_string(),
            ffi::stream_bit_rate(info),
            ffi::stream_sample_rate(info),
            ffi::stream_channels(info),
        );
        QString::from(text.as_str())
    }
}
