//! What Clock's window itself keeps between two starts: the stopwatch, and the cities of the
//! world clock by their numbers. The alarms and timers are the ringer's.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::cities;
use super::stopwatch::Stopwatch;

pub const MAX_CITIES: usize = 30;
pub const TOO_MANY_CITIES: &str = "That's 30 cities, the most Clock can keep. Remove one first.";
pub const NO_SUCH_CITY: &str = "Clock doesn't know that city.";

const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    version: u32,
    pub stopwatch: Stopwatch,
    /// Each one is in the list of cities, and here only once.
    cities: Vec<u32>,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept {
            version: VERSION,
            stopwatch: Stopwatch::default(),
            cities: Vec::new(),
        }
    }
}

impl Kept {
    /// What `json` says was kept. The error is for the log.
    pub fn read(json: &[u8]) -> Result<Kept, String> {
        let mut kept: Kept = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let once = kept.cities.iter().collect::<HashSet<_>>().len() == kept.cities.len();
        if kept.version != VERSION
            || !kept.stopwatch.is_sound()
            || kept.cities.len() > MAX_CITIES
            || !once
        {
            return Err("it isn't one of ours".to_owned());
        }
        // An older Plutos may not have a city that a newer one had.
        kept.cities.retain(|id| cities::city(*id).is_some());
        Ok(kept)
    }

    /// Their numbers, in the order they are shown.
    pub fn cities(&self) -> &[u32] {
        &self.cities
    }

    /// Adds a city at the end, or where Undo says it was. One that is there already stays there.
    pub fn add_city(&mut self, id: u32, at: Option<usize>) -> Result<(), &'static str> {
        if self.cities.contains(&id) {
            return Ok(());
        }
        if cities::city(id).is_none() {
            return Err(NO_SUCH_CITY);
        }
        if self.cities.len() >= MAX_CITIES {
            return Err(TOO_MANY_CITIES);
        }
        let end = self.cities.len();
        self.cities.insert(at.map_or(end, |at| at.min(end)), id);
        Ok(())
    }

    /// One that isn't there any more is no error.
    pub fn remove_city(&mut self, id: u32) {
        self.cities.retain(|c| *c != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONDON: u32 = 2643743;
    const NEW_YORK: u32 = 5128581;
    const MUMBAI: u32 = 1275339;

    fn with(cities: &[u32]) -> Kept {
        let mut kept = Kept::default();
        for id in cities {
            kept.add_city(*id, None).expect("a city");
        }
        kept
    }

    #[test]
    fn cities_stay_in_the_order_they_were_added() {
        let mut kept = with(&[LONDON, NEW_YORK, MUMBAI]);
        assert_eq!(kept.cities(), [LONDON, NEW_YORK, MUMBAI]);
        kept.add_city(LONDON, None).expect("it is there");
        kept.add_city(LONDON, Some(2)).expect("it is there");
        assert_eq!(
            kept.cities(),
            [LONDON, NEW_YORK, MUMBAI],
            "none twice, and it stays in its place"
        );
        // Deleted, and Undo.
        kept.remove_city(NEW_YORK);
        kept.remove_city(NEW_YORK);
        assert_eq!(kept.cities(), [LONDON, MUMBAI]);
        kept.add_city(NEW_YORK, Some(1)).expect("it comes back");
        assert_eq!(kept.cities(), [LONDON, NEW_YORK, MUMBAI]);
        // The others went meanwhile.
        let mut kept = Kept::default();
        kept.add_city(MUMBAI, Some(250)).expect("a city");
        assert_eq!(kept.cities(), [MUMBAI]);
        assert_eq!(kept.add_city(0, None), Err(NO_SUCH_CITY));
    }

    #[test]
    fn thirty_cities_at_most() {
        // Six cities for each letter that a name can begin with.
        let found = ["a", "b", "c", "d", "e", "f"]
            .into_iter()
            .flat_map(cities::find);
        let many: Vec<u32> = found.map(|c| c.id).take(MAX_CITIES + 1).collect();
        let mut kept = with(&many[..MAX_CITIES]);
        assert_eq!(kept.add_city(many[MAX_CITIES], None), Err(TOO_MANY_CITIES));
        assert_eq!(kept.add_city(many[0], None), Ok(()), "it is there");
        assert_eq!(kept.cities(), &many[..MAX_CITIES]);
    }

    #[test]
    fn what_was_kept_reads_back() {
        let kept = with(&[MUMBAI, LONDON]);
        let text = serde_json::to_vec(&kept).expect("JSON");
        assert_eq!(Kept::read(&text), Ok(kept));
        // A city that this list doesn't have is left out, and the others stay.
        let text = r#"{"version":1,"stopwatch":{"since":null,"before_ms":7,"laps":[]},"cities":[1275339,4000000000,2643743]}"#;
        let kept = Kept::read(text.as_bytes()).expect("one of ours");
        assert_eq!(kept.cities(), [MUMBAI, LONDON]);
    }

    #[test]
    fn what_isnt_ours_is_refused() {
        let good = serde_json::to_value(with(&[LONDON])).expect("JSON");
        let changed = |change: fn(&mut serde_json::Value)| {
            let mut v = good.clone();
            change(&mut v);
            v.to_string()
        };
        let many: Vec<u32> = (1..=31).collect();
        for (what, text) in [
            ("nothing", String::new()),
            ("half of it", r#"{"version":1,"stopw"#.to_owned()),
            (
                "one from a newer Plutos",
                changed(|v| v["version"] = 2.into()),
            ),
            (
                "one with more in it",
                changed(|v| v["theme"] = "dark".into()),
            ),
            (
                "one with a city twice",
                changed(|v| v["cities"] = serde_json::json!([LONDON, MUMBAI, LONDON])),
            ),
            (
                "31 cities",
                format!(
                    r#"{{"version":1,"stopwatch":{{"since":null,"before_ms":0,"laps":[]}},"cities":{many:?}}}"#
                ),
            ),
            (
                "a stopwatch that can't be",
                changed(|v| v["stopwatch"]["before_ms"] = u64::MAX.into()),
            ),
            (
                "a city with its name",
                changed(|v| v["cities"] = serde_json::json!(["London"])),
            ),
        ] {
            assert!(Kept::read(text.as_bytes()).is_err(), "{what}");
        }
    }
}
