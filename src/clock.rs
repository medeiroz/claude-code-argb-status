//! The time, as the program needs it: milliseconds since the epoch, and the local time of day.

use std::time::{SystemTime, UNIX_EPOCH};

/// The time now in milliseconds since the epoch.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The local date and time: year, month, day, hour, minute, second.
#[cfg(windows)]
pub fn local_time() -> [u16; 6] {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut time = SystemTime::default();
    // SAFETY: fills the structure we own; takes no other argument.
    unsafe { GetLocalTime(&mut time) };
    [time.year, time.month, time.day, time.hour, time.minute, time.second]
}

#[cfg(not(windows))]
pub fn local_time() -> [u16; 6] {
    let seconds = now_ms() / 1000;
    [1970, 1, 1, ((seconds / 3600) % 24) as u16, ((seconds / 60) % 60) as u16, (seconds % 60) as u16]
}

/// Minutes since local midnight, for the quiet hours.
pub fn local_minutes() -> u32 {
    let [_, _, _, hour, minute, _] = local_time();
    u32::from(hour) * 60 + u32::from(minute)
}

/// `2026-12-01 14:03:09`
pub fn local_stamp() -> String {
    let [year, month, day, hour, minute, second] = local_time();
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}
