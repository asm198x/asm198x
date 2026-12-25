//! Clock input for lwasm's date records and SjASMPlus's `__DATE__` and `__TIME__`.

/// A UTC build timestamp: the date and time lwasm's date directives write,
/// and SjASMPlus's `__DATE__` and `__TIME__` give.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Timestamp {
    fields: [u8; 6],
    weekday: usize,
}

impl Timestamp {
    /// Convert signed Unix seconds to UTC. Returns `None` outside
    /// 1900-01-01 through 2155-12-31, the range of the one-byte year offset.
    pub fn from_unix_seconds(seconds: i64) -> Option<Self> {
        const START: i64 = -2_208_988_800; // 1900-01-01, Monday
        const END: i64 = 5_869_584_000; // 2156-01-01, exclusive
        if !(START..END).contains(&seconds) {
            return None;
        }
        let elapsed = seconds - START;
        let mut days = elapsed / 86_400;
        let weekday = (days % 7) as usize;
        let mut year = 1900;
        while days >= year_days(year) {
            days -= year_days(year);
            year += 1;
        }
        let mut month_lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        month_lengths[1] += year_days(year) - 365;
        let mut month = 1;
        for length in month_lengths {
            if days < length {
                break;
            }
            days -= length;
            month += 1;
        }
        Some(Self {
            fields: [
                (year - 1900) as u8,
                month,
                (days + 1) as u8,
                (elapsed / 3600 % 24) as u8,
                (elapsed / 60 % 60) as u8,
                (elapsed % 60) as u8,
            ],
            weekday,
        })
    }

    /// `2000-02-29`, as SjASMPlus writes a date.
    pub(crate) fn date(self) -> String {
        let [year_offset, month, day, ..] = self.fields;
        format!("{}-{month:02}-{day:02}", 1900 + u16::from(year_offset))
    }

    /// `01:02:03`, as SjASMPlus writes a time.
    pub(crate) fn time(self) -> String {
        let [.., hour, minute, second] = self.fields;
        format!("{hour:02}:{minute:02}:{second:02}")
    }

    pub(super) fn binary(self) -> [u8; 6] {
        self.fields
    }

    pub(super) fn text(self) -> String {
        const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let [year_offset, month, day, hour, minute, second] = self.fields;
        let weekday = WEEKDAYS[self.weekday];
        let month = MONTHS[usize::from(month - 1)];
        let year = 1900 + u16::from(year_offset);
        format!("{weekday} {month} {day:>2} {hour:02}:{minute:02}:{second:02} {year}")
    }
}

fn year_days(year: i64) -> i64 {
    365 + i64::from(year % 4 == 0 && (year % 100 != 0 || year % 400 == 0))
}
