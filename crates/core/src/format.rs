//! Text for rates and sizes.

/// "24 ms".
pub fn latency(latency: std::time::Duration) -> String {
    format!("{} ms", (latency.as_secs_f64() * 1e3).round().max(1.0))
}

/// Bytes per second: "0 B/s", "23 KB/s", "2.9 MB/s".
pub fn rate(bytes_per_second: f64) -> String {
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut value = bytes_per_second.max(0.0);
    let mut unit = 0;
    // 999.5 would print as "1000".
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 || value >= 99.95 {
        return format!("{value:.0} {}", UNITS[unit]);
    }
    let text = format!("{value:.1}");
    format!(
        "{} {}",
        text.strip_suffix(".0").unwrap_or(&text),
        UNITS[unit]
    )
}

/// "6.1 of 16 GB", counted the way memory is sold.
pub fn memory(used: u64, total: u64) -> String {
    let [used, total] = [used, total].map(|b| b as f64 / (1u64 << 30) as f64);
    format!("{used:.1} of {total:.0} GB")
}

/// "312 of 494 GB", counted the way Finder and File Explorer each count.
pub fn disk(used: u64, total: u64) -> String {
    format!("{:.0} of {:.0} GB", disk_gb(used), disk_gb(total))
}

/// "182 GB", counted likewise.
pub fn disk_size(bytes: u64) -> String {
    format!("{:.0} GB", disk_gb(bytes))
}

fn disk_gb(bytes: u64) -> f64 {
    let gb = if cfg!(target_os = "macos") {
        1e9
    } else {
        (1u64 << 30) as f64
    };
    bytes as f64 / gb
}

/// "2.4 GB", "116 MB", counted the way memory is sold.
pub fn size(bytes: u64) -> String {
    let mb = bytes as f64 / (1u64 << 20) as f64;
    if mb < 999.5 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.0)
    }
}

/// "3 d 4 h", or as `minutes` within a day.
pub fn uptime(seconds: u64) -> String {
    let minutes_up = (seconds / 60) as u32;
    match (minutes_up / 1440, minutes_up % 1440 / 60) {
        (0, _) => minutes(minutes_up),
        (d, 0) => format!("{d} d"),
        (d, h) => format!("{d} d {h} h"),
    }
}

/// "45 min", "2 h 5 min".
pub fn minutes(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_step_through_units() {
        let cases = [
            (0.0, "0 B/s"),
            (-1.0, "0 B/s"),
            (999.0, "999 B/s"),
            (1000.0, "1 KB/s"),
            (23.0 * 1024.0, "23 KB/s"),
            (2.94 * 1048576.0, "2.9 MB/s"),
            (99.96 * 1048576.0, "100 MB/s"),
            (1023.0 * 1048576.0, "1 GB/s"),
        ];
        for (bytes, text) in cases {
            assert_eq!(rate(bytes), text);
        }
    }

    #[test]
    fn sizes_and_times_read_naturally() {
        assert_eq!(memory(6 << 30, 16 << 30), "6.0 of 16 GB");
        assert_eq!([45, 120, 125].map(minutes), ["45 min", "2 h", "2 h 5 min"]);
        assert_eq!([116 << 20, 2458 << 20].map(size), ["116 MB", "2.4 GB"]);
        assert_eq!(
            [300, 86400, 273600].map(uptime),
            ["5 min", "1 d", "3 d 4 h"]
        );
    }
}
