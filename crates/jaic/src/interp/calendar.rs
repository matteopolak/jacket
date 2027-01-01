//! The Gregorian calendar in UTC: what `struct tm` and `SYSTEMTIME` hold.

pub(super) const SECONDS_PER_DAY: i64 = 86_400;

/// A date and time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DateTime {
    pub year: i64,
    /// 1 to 12.
    pub month: i64,
    /// 1 to 31.
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

impl DateTime {
    /// The date and time `seconds` after 1970-01-01 00:00:00.
    pub(super) fn at(seconds: i64) -> DateTime {
        let of_day = seconds.rem_euclid(SECONDS_PER_DAY);
        // Howard Hinnant's algorithm, on years that start in March.
        let shifted = seconds.div_euclid(SECONDS_PER_DAY) + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let march_month = (5 * day_of_year + 2) / 153;
        let month = if march_month < 10 {
            march_month + 3
        } else {
            march_month - 9
        };

        DateTime {
            year: year_of_era + era * 400 + i64::from(month <= 2),
            month,
            day: day_of_year - (153 * march_month + 2) / 5 + 1,
            hour: of_day / 3_600,
            minute: of_day % 3_600 / 60,
            second: of_day % 60,
        }
    }

    /// Seconds since 1970-01-01 00:00:00.
    pub(super) fn seconds(self) -> i64 {
        self.days() * SECONDS_PER_DAY + self.hour * 3_600 + self.minute * 60 + self.second
    }

    /// Days since 1970-01-01.
    fn days(self) -> i64 {
        let year = self.year - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let march_month = if self.month > 2 {
            self.month - 3
        } else {
            self.month + 9
        };
        let day_of_year = (153 * march_month + 2) / 5 + self.day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

        era * 146_097 + day_of_era - 719_468
    }

    /// 0 for Sunday.
    pub(super) fn weekday(self) -> i64 {
        // 1970-01-01 was a Thursday.
        (self.days() + 4).rem_euclid(7)
    }

    /// Days since 1 January.
    pub(super) fn day_of_year(self) -> i64 {
        self.days()
            - DateTime {
                month: 1,
                day: 1,
                ..self
            }
            .days()
    }
}

#[cfg(test)]
mod tests {
    use super::DateTime;

    #[test]
    fn a_time_round_trips_through_its_date() {
        // The epoch, a second before it, a leap day and the end of a century that has none.
        for seconds in [0, -1, 951_782_400, -2_203_891_201, 4_107_542_399] {
            assert_eq!(DateTime::at(seconds).seconds(), seconds);
        }

        let leap = DateTime::at(951_782_400);

        assert_eq!((leap.year, leap.month, leap.day), (2000, 2, 29));
        assert_eq!((leap.weekday(), leap.day_of_year()), (2, 59));
    }
}
