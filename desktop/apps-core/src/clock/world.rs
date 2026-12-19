//! The rows of the world clock: what a city is called there, and its time. The rules of the time
//! zones are the system's, so how far a clock is ahead of UTC is passed in.

use chrono::{DateTime, FixedOffset, Utc};

use super::cities::{self, City};
use super::words;

/// What a row says when the system has no rules for the city's time zone.
const NO_ZONE: &str = "This computer doesn't know the time there.";

/// "London", and with its country when a bigger city has the same name: "London, Canada". (Also
/// when six bigger ones only begin with it: it is the first thing found by its name or it isn't.)
pub fn called(city: &City) -> String {
    let biggest = cities::find(city.name)
        .into_iter()
        .find(|c| c.name == city.name);
    if biggest.is_some_and(|c| c.id == city.id) {
        city.name.to_owned()
    } else {
        format!("{}, {}", city.name, city.country)
    }
}

/// The clock of a city.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    /// "21:48", or "9:48 PM".
    pub time: String,
    /// "Tomorrow, 5 hours 30 minutes ahead of you".
    pub apart: String,
}

/// What a city's clock shows, seen from here. `here` and `there`: how far each clock is ahead of
/// UTC now, in seconds; `there` is `None` when the system doesn't know the city's time zone.
pub fn there(now: DateTime<Utc>, here: i32, there: Option<i32>, h12: bool) -> There {
    let zones = FixedOffset::east_opt(here).zip(there.and_then(FixedOffset::east_opt));
    let Some((here, there)) = zones else {
        return There {
            time: String::new(),
            apart: NO_ZONE.to_owned(),
        };
    };
    let day = |zone: &FixedOffset| now.with_timezone(zone).date_naive();
    let days = (day(&there) - day(&here)).num_days();
    There {
        time: words::time_of(now, h12, &there),
        apart: words::apart(here.local_minus_utc(), there.local_minus_utc(), days),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::collections::{HashMap, HashSet};

    const HOUR: i32 = 3600;
    const KOLKATA: i32 = 5 * HOUR + HOUR / 2;

    #[test]
    fn a_city_with_a_bigger_namesake_has_its_country() {
        for (id, wanted) in [
            (2643743, "London"),
            (6058560, "London, Canada"),
            (1275339, "Mumbai"),
            (5128581, "New York"),
        ] {
            let city = cities::city(id).expect("a city");
            assert_eq!(called(&city), wanted);
        }
    }

    #[test]
    fn no_two_cities_look_the_same() {
        let mut named: HashMap<&str, Vec<City>> = HashMap::new();
        for line in include_str!("../../data/cities.tsv").lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let city = City {
                id: parts[0].parse().expect("a number"),
                name: parts[1],
                country: parts[2],
                zone: parts[3],
            };
            named.entry(city.name).or_default().push(city);
        }
        let mut twice = 0;
        for (name, cities) in named.iter().filter(|(_, cities)| cities.len() > 1) {
            twice += 1;
            let shown: HashSet<String> = cities.iter().map(called).collect();
            assert_eq!(shown.len(), cities.len(), "{name}");
        }
        assert!(twice > 20, "only {twice} names that come twice");
    }

    #[test]
    fn the_clock_of_a_city() {
        // 21:48 on Thursday 17 December in Kolkata.
        let now = Utc.with_ymd_and_hms(2026, 12, 17, 16, 18, 59).unwrap();
        for (ahead, h24, h12, apart) in [
            (0, "16:18", "4:18 PM", "5 hours 30 minutes behind you"),
            (
                -5 * HOUR,
                "11:18",
                "11:18 AM",
                "10 hours 30 minutes behind you",
            ),
            (
                11 * HOUR,
                "3:18",
                "3:18 AM",
                "Tomorrow, 5 hours 30 minutes ahead of you",
            ),
            (KOLKATA, "21:48", "9:48 PM", "The same time as you"),
        ] {
            for (h12, time) in [(false, h24), (true, h12)] {
                let seen = there(now, KOLKATA, Some(ahead), h12);
                assert_eq!((seen.time.as_str(), seen.apart.as_str()), (time, apart));
            }
        }
        // Friday in Kolkata is still Thursday in London.
        let later = Utc.with_ymd_and_hms(2026, 12, 17, 20, 0, 0).unwrap();
        assert_eq!(
            there(later, KOLKATA, Some(0), false).apart,
            "Yesterday, 5 hours 30 minutes behind you"
        );
    }

    #[test]
    fn a_time_zone_the_system_doesnt_know_has_no_time() {
        for ahead in [None, Some(24 * HOUR), Some(i32::MIN)] {
            let seen = there(Utc::now(), 0, ahead, false);
            assert_eq!((seen.time.as_str(), seen.apart.as_str()), ("", NO_ZONE));
        }
    }
}
