use std::{io, mem::MaybeUninit};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LocalDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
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
