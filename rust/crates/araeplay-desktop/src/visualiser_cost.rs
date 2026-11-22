//! The measurement of the cost of the visualiser (the test `tst_visualisercost_rs`). It is the Rust port of the measurement in
//! `src/ui/glue/autotests/tst_visualisercost.cpp`.
//!
//! A real mpv player plays a file through the null audio output. The function gives the CPU time of the process, in percent of one core,
//! while the file plays for the time that the caller gives. The filter and the requests are switches. With the requests on, the function
//! asks for the levels 30 times a second and feeds them to the bar levels, as the visualiser does. The product has no code that
//! the C++ test measures (the C++ timer of the controller), so this function does the same work in the same rhythm: the request, the
//! analysis in mpv, and the update of the bars.

use std::fs;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use araeplay_desktop_logic::visualiser::BarLevels;
use araeplay_mpv::{MpvPlayer, Options, PlayerEvent};

#[cxx_qt::bridge]
mod ffi {
    #[namespace = "Araeplay::Testing"]
    extern "Rust" {
        /// The CPU time of the process in percent of one core while the file plays for `seconds`. The player has the measurement filter
        /// when `filter` is true, and gets 30 requests for the levels each second when `requests` is true. The result is negative when the
        /// player does not start.
        fn visualiser_cost_measure(file: &str, filter: bool, requests: bool, seconds: f64) -> f64;
    }
}

/// The unit of the times in /proc/self/stat (USER_HZ). It is 100 on Linux.
const CLOCK_TICKS_PER_SECOND: f64 = 100.0;

/// The CPU time of the process in seconds (user and system, all threads).
fn process_cpu() -> f64 {
    let Ok(stat) = fs::read_to_string("/proc/self/stat") else {
        return 0.0;
    };
    // After ")" the first field is the state (field 3). The user time is field 14 and the system time is field 15.
    let Some(end) = stat.rfind(')') else {
        return 0.0;
    };
    let fields: Vec<&str> = stat[end + 2..].split(' ').collect();
    let ticks = |index: usize| {
        fields
            .get(index)
            .and_then(|f| f.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    (ticks(11) + ticks(12)) / CLOCK_TICKS_PER_SECOND
}

fn visualiser_cost_measure(file: &str, filter: bool, requests: bool, seconds: f64) -> f64 {
    let notify = Arc::new((Mutex::new(false), Condvar::new()));
    let signal = Arc::clone(&notify);
    let options = Options {
        audio_output: "null".to_owned(),
        ..Options::default()
    };
    let Ok(mut player) = MpvPlayer::new(&options, move || {
        let (flag, condition) = &*signal;
        *flag.lock().unwrap() = true;
        condition.notify_all();
    }) else {
        return -1.0;
    };
    let mut bars = BarLevels::new();
    let handle = |player: &mut MpvPlayer, bars: &mut BarLevels, timeout: Duration| {
        let (flag, condition) = &*notify;
        let guard = flag.lock().unwrap();
        let (mut guard, _) = condition
            .wait_timeout_while(guard, timeout, |woken| !*woken)
            .unwrap();
        *guard = false;
        drop(guard);
        for event in player.process_events() {
            if let PlayerEvent::AnalysisReady(frame) = event {
                bars.update(&frame, 0.033);
            }
        }
    };
    player.process_events();
    player.set_analysis_enabled(filter);
    player.load(file, false, 0.0);
    // Let the file start.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        handle(&mut player, &mut bars, Duration::from_millis(33));
    }
    let before = process_cpu();
    let clock = Instant::now();
    let interval = Duration::from_millis(33);
    let mut next_request = Instant::now();
    while clock.elapsed().as_secs_f64() < seconds {
        let now = Instant::now();
        if now >= next_request {
            if requests {
                player.request_analysis();
            }
            next_request = now + interval;
        }
        handle(
            &mut player,
            &mut bars,
            next_request.saturating_duration_since(Instant::now()),
        );
    }
    let used = process_cpu() - before;
    let elapsed = clock.elapsed().as_secs_f64();
    player.stop();
    used / elapsed * 100.0
}
