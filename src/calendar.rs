use std::{io, mem::MaybeUninit};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LocalDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl LocalDate {
    pub fn valid(self) -> bool {
        (1..=9999).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=days_in_month(self.year, self.month)).contains(&self.day)
    }
    pub fn month_start(self) -> Self {
        Self { day: 1, ..self }
    }
    pub fn label(self) -> String {
        if !self.valid() {
            return "Invalid date".into();
        }
        let year = self.year - i32::from(self.month < 3);
        let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let weekday = (year + year / 4 - year / 100
            + year / 400
            + offsets[usize::from(self.month - 1)]
            + i32::from(self.day))
            % 7;
        let names = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        format!(
            "{} {} {} {}",
            self.year,
            MONTHS[usize::from(self.month - 1)],
            self.day,
            names[weekday as usize]
        )
    }
}

pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

pub fn shift_month(month: LocalDate, offset: i32) -> io::Result<LocalDate> {
    if !month.valid() {
        return Err(io::Error::other("invalid calendar month"));
    }
    let index = i64::from(month.year) * 12 + i64::from(month.month) - 1 + i64::from(offset);
    let year = index.div_euclid(12);
    if !(1..=9999).contains(&year) {
        return Err(io::Error::other("calendar month exceeds supported years"));
    }
    Ok(LocalDate {
        year: year as i32,
        month: (index.rem_euclid(12) + 1) as u8,
        day: 1,
    })
}

/// week_start uses Sunday0 through Saturday6, matching java Calendar after zero-basing
pub fn month_cells(month: LocalDate, week_start: u8) -> io::Result<Vec<Option<LocalDate>>> {
    if !month.valid() || week_start > 6 {
        return Err(io::Error::other("invalid calendar grid"));
    }
    let table = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = month.year - i32::from(month.month < 3);
    let weekday =
        (year + year / 4 - year / 100 + year / 400 + table[usize::from(month.month - 1)] + 1) % 7;
    let offset = (weekday + 7 - i32::from(week_start)) % 7;
    let mut cells = vec![None; offset as usize];
    for day in 1..=days_in_month(month.year, month.month) {
        cells.push(Some(LocalDate { day, ..month }));
    }
    while !cells.len().is_multiple_of(7) {
        cells.push(None);
    }
    Ok(cells)
}

fn local_tm(milliseconds: u64) -> io::Result<libc::tm> {
    let seconds = libc::time_t::try_from(milliseconds / 1000).map_err(io::Error::other)?;
    let mut output = MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers are valid for this synchronous call, output is exclusively borrowed
    let result = unsafe { libc::localtime_r(&seconds, output.as_mut_ptr()) };
    if result.is_null() {
        return Err(io::Error::other("local calendar conversion failed"));
    }
    // SAFETY: successful localtime_r initialized tm, its borrowed zone pointer is never dereferenced
    Ok(unsafe { output.assume_init() })
}

pub fn local_date(milliseconds: u64) -> io::Result<LocalDate> {
    let tm = local_tm(milliseconds)?;
    Ok(LocalDate {
        year: tm
            .tm_year
            .checked_add(1900)
            .ok_or_else(|| io::Error::other("calendar year overflow"))?,
        month: (tm.tm_mon + 1) as u8,
        day: tm.tm_mday as u8,
    })
}

/// normalize calendar days through the system timezone, never subtract fixed 24-hour durations
pub fn range_start(now: u64, days: u32) -> io::Result<i128> {
    if days == 0 || days > 90 {
        return Err(io::Error::other("invalid dashboard day range"));
    }
    let mut tm = local_tm(now)?;
    tm.tm_hour = 0;
    tm.tm_min = 0;
    tm.tm_sec = 0;
    tm.tm_mday -= days as i32 - 1;
    tm.tm_isdst = -1;
    // SAFETY: tm is initialized and exclusively borrowed, mktime normalizes it synchronously
    let seconds = unsafe { libc::mktime(&mut tm) };
    if seconds == -1 {
        return Err(io::Error::other("local calendar boundary failed"));
    }
    Ok(seconds as i128 * 1000)
}

pub fn format_local(milliseconds: u64) -> io::Result<String> {
    let tm = local_tm(milliseconds)?;
    let date = local_date(milliseconds)?;
    Ok(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        date.year, date.month, date.day, tm.tm_hour, tm.tm_min
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_ranges_end_at_local_midnight_without_mutating_timezone() {
        let now = 1_798_900_000_123;
        let start = range_start(now, 1).unwrap();
        assert!(start <= now as i128);
        let tm = local_tm(start as u64).unwrap();
        assert_eq!((tm.tm_hour, tm.tm_min, tm.tm_sec), (0, 0, 0));
        assert_eq!(local_date(start as u64).unwrap(), local_date(now).unwrap());
        for days in [7, 30, 90] {
            assert!(range_start(now, days).unwrap() < start);
        }
        assert!(range_start(now, 0).is_err());
    }
}
