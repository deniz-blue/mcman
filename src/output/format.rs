use std::time::Duration;

use unicode_width::UnicodeWidthStr;

use crate::output::task::Amount;

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

pub fn columns(text: &str) -> u16 {
    text.width() as u16
}

pub fn ratio(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 1.0;
    }

    done as f64 / total as f64
}

pub fn bytes(size: u64) -> String {
    let (scale, unit) = unit_of(size);

    format!("{} {unit}", scaled(size, scale))
}

pub fn amount(amount: Amount) -> String {
    match amount {
        Amount::Bytes(size) => bytes(size),
        Amount::Files(1) => "1 file".to_owned(),
        Amount::Files(count) => format!("{count} files"),
    }
}

pub fn byte_fraction(done: u64, total: u64) -> String {
    let (scale, unit) = unit_of(total);

    format!("{}/{} {unit}", scaled(done, scale), scaled(total, scale))
}

pub fn duration(time: Duration) -> String {
    let seconds = time.as_secs_f64();

    if seconds < 60.0 {
        format!("{seconds:.1}s")
    } else {
        format!("{}m {:02}s", time.as_secs() / 60, time.as_secs() % 60)
    }
}

fn unit_of(size: u64) -> (f64, &'static str) {
    let mut scale = 1.0;

    for unit in UNITS {
        if (size as f64) < scale * 1024.0 {
            return (scale, unit);
        }
        scale *= 1024.0;
    }

    (scale, UNITS[UNITS.len() - 1])
}

fn scaled(size: u64, scale: f64) -> String {
    let value = size as f64 / scale;

    if scale > 1.0 && value < 100.0 {
        format!("{value:.1}")
    } else {
        format!("{}", value.round())
    }
}
