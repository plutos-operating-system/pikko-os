//! What a typed sentence asks for: "wake me at 8 tomorrow", "10 minutes for rice".
//!
//! It is understood or refused, never guessed: a wrong alarm is worse than a question. A sentence
//! has
//!
//! 1. perhaps a beginning: "wake me up", "set a timer";
//! 2. time words: a time, perhaps with days or a date, or else a length;
//! 3. perhaps one name, before the time words, behind them or between them;
//!
//! and nothing else. So "every other Monday", "8 or 9" and "turn off the 7:00 alarm" aren't
//! understood.

use std::ops::Range;

use chrono::{
    DateTime, Datelike, Days as Later, NaiveDate, TimeDelta, TimeZone, Timelike, Utc, Weekday,
};

use super::keeper::{AlarmEdit, day_for};
use super::{Alarm, Days, MAX_GAP_MINUTES, instant};

/// In characters.
pub const MAX_SENTENCE: usize = 200;
/// "Wake me in …" goes this far.
const MAX_AHEAD_S: u64 = 7 * 24 * 60 * 60;
/// What an alarm that only says "wake me" is called.
const WAKE_UP: &str = "Wake up";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Alarm(AlarmEdit),
    Timer { seconds: u32, name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotClear {
    Unknown,
    /// "12", where both halves of the day are possible.
    NoonOrMidnight,
    /// "At 7" on a 12-hour clock, where both halves of the day are possible. Nothing is set until
    /// the person says which ([`understand_in`]).
    MorningOrEvening,
}

/// Which half of the day an hour that could be either is in: before noon or after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    Am,
    Pm,
}

impl Half {
    /// `minute`: of the day.
    fn has(self, minute: i16) -> bool {
        (minute < 12 * 60) == (self == Half::Am)
    }
}

impl NotClear {
    pub fn words(self) -> &'static str {
        match self {
            NotClear::Unknown => {
                "I didn't get that. Try “Wake me at 8 tomorrow” or “10 minutes for rice”."
            }
            NotClear::NoonOrMidnight => "Is that noon or midnight? Say one of the two.",
            NotClear::MorningOrEvening => "Morning or evening?",
        }
    }
}

// ------------------------------------------------------------------- words

/// A word, a number ("8", "8:30", "1.5") or a sign, and where it stands in the sentence.
#[derive(Debug)]
struct Word {
    low: String,
    at: Range<usize>,
    /// A comma or another sign was left out before it.
    apart: bool,
}

/// The words of `said` in lower case. "1h30" is three of them, "a.m." is "am". Commas, full stops,
/// quotes and the like are left out, but a name that is cut out of the sentence still has them.
fn words(said: &str) -> Vec<Word> {
    let chars: Vec<(usize, char)> = said.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|(_, c)| *c);
    let digit = |i: usize| at(i).is_some_and(|c| c.is_ascii_digit());
    let letter = |i: usize| at(i).is_some_and(|c| c.is_alphabetic() || matches!(c, '\'' | '’'));
    let mut all = Vec::new();
    let (mut i, mut apart) = (0, false);
    while i < chars.len() {
        let start = i;
        if digit(i) {
            while digit(i) || (matches!(at(i), Some(':' | '.')) && digit(i + 1)) {
                i += 1;
            }
        } else if letter(i) {
            while letter(i) || (at(i) == Some('.') && letter(i + 1)) {
                i += 1;
            }
        } else {
            i += 1;
        }
        let place = chars[start].0..chars.get(i).map_or(said.len(), |(byte, _)| *byte);
        let low = said[place.clone()].to_lowercase().replace('’', "'");
        let low = match low.trim().trim_matches('\'') {
            "" if at(start).is_some_and(char::is_whitespace) => continue,
            "" | "," | "." | "!" | "?" | ";" | ":" | "\"" | "“" | "”" | "‘" | "(" | ")" | "…" =>
            {
                apart = true;
                continue;
            }
            "a.m" => "am",
            "p.m" => "pm",
            "–" | "—" => "-",
            "&" | "+" => "and",
            "@" => "at",
            word => word,
        };
        all.push(Word {
            low: low.to_owned(),
            at: place,
            apart,
        });
        apart = false;
    }
    all
}

/// Some words that stand together, easy to look at.
#[derive(Clone, Copy)]
struct Text<'a>(&'a [Word]);

impl<'a> Text<'a> {
    fn len(self) -> usize {
        self.0.len()
    }

    /// The word at `i`, or an empty one after the end.
    fn low(self, i: usize) -> &'a str {
        self.0.get(i).map_or("", |w| w.low.as_str())
    }

    fn is(self, i: usize, any: &[&str]) -> bool {
        any.contains(&self.low(i))
    }

    fn is_digits(self, i: usize) -> bool {
        self.low(i).starts_with(|c: char| c.is_ascii_digit())
    }

    /// The place after `phrase`, when it stands at `i`.
    fn after(self, i: usize, phrase: &str) -> Option<usize> {
        let mut j = i;
        for word in phrase.split(' ') {
            if self.low(j) != word {
                return None;
            }
            j += 1;
        }
        Some(j)
    }

    /// The place after the first of `phrases` that stands at `i`.
    fn after_any(self, i: usize, phrases: &[&str]) -> Option<usize> {
        phrases.iter().find_map(|p| self.after(i, p))
    }

    /// The place after a word of `any` when one stands at `i`, else `i`.
    fn skip(self, i: usize, any: &[&str]) -> usize {
        if self.is(i, any) { i + 1 } else { i }
    }
}

/// Whether `typed` is `word` with one slip: a letter too many, missing or wrong, or two swapped.
fn is_slip(typed: &str, word: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (typed.chars().collect(), word.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    let end = a.iter().rev().zip(b.iter().rev());
    let end = end.take_while(|(x, y)| x == y).count();
    match (&a[..a.len() - end], &b[..b.len() - end]) {
        ([], [_]) | ([_], [] | [_]) => true,
        ([x, y], [v, w]) => x == w && y == v,
        _ => false,
    }
}

// ----------------------------------------------------------------- numbers

const UP_TO_19: &str = "zero one two three four five six seven eight nine ten eleven twelve \
                        thirteen fourteen fifteen sixteen seventeen eighteen nineteen";
const TENS: &str = "twenty thirty forty fifty sixty seventy eighty ninety";

/// Which word of `list` it is, counted from 0.
fn place(word: &str, list: &str) -> Option<u32> {
    let i = list.split(' ').position(|w| w == word)?;
    u32::try_from(i).ok()
}

fn among(word: &str, list: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

/// "8" or "twenty-five", and the place after it.
fn number(t: Text<'_>, i: usize) -> Option<(u32, usize)> {
    let w = t.low(i);
    if !w.is_empty() && w.len() <= 5 && w.bytes().all(|b| b.is_ascii_digit()) {
        return Some((w.parse().ok()?, i + 1));
    }
    if let Some(n) = place(w, UP_TO_19) {
        return Some((n, i + 1));
    }
    let tens = 20 + 10 * place(w, TENS)?;
    let j = t.skip(i + 1, &["-"]);
    match place(t.low(j), UP_TO_19) {
        Some(n @ 1..=9) => Some((tens + n, j + 1)),
        _ => Some((tens, i + 1)),
    }
}

// ----------------------------------------------------------------- lengths

/// The seconds in one of it.
fn unit(word: &str) -> Option<u64> {
    let slip = |words: [&str; 2]| words.iter().any(|w| is_slip(word, w));
    match word {
        "hour" | "hours" | "hr" | "hrs" | "h" => Some(3600),
        "minute" | "minutes" | "min" | "mins" | "m" => Some(60),
        "second" | "seconds" | "sec" | "secs" | "s" => Some(1),
        _ if slip(["minute", "minutes"]) => Some(60),
        _ if slip(["second", "seconds"]) => Some(1),
        _ => None,
    }
}

const FRACTIONS: [(&str, u64, u64); 8] = [
    ("half an", 1, 2),
    ("half a", 1, 2),
    ("a half", 1, 2),
    ("half", 1, 2),
    ("three quarters of an", 3, 4),
    ("a quarter of an", 1, 4),
    ("quarter of an", 1, 4),
    ("a quarter", 1, 4),
];

/// "10 minutes", "1 hour 30", "1.5 hours", "an hour and a half", "half an hour": the seconds, and
/// the place after it.
fn length(t: Text<'_>, i: usize) -> Option<(u64, usize)> {
    for (words, n, of) in FRACTIONS {
        if let Some(j) = t.after(i, words)
            && let Some(one) = unit(t.low(j)).filter(|one| *one > 1)
        {
            return Some((one * n / of, j + 1));
        }
    }
    let (mut all, mut one, mut i) = some_of(t, i)?;
    while let Some((more, smaller, j)) = some_of(t, t.skip(i, &["and"]))
        && smaller < one
    {
        (all, one, i) = (all + more, smaller, j);
    }
    // "1 hour 30". With more behind it, as in "1 hour 30 push-ups", it isn't clear.
    if one > 1
        && let Some((n @ 10..=59, j)) = number(t, i)
        && !t.0[i].apart
    {
        let ends = j == t.len() || t.is(j, &["for", "called", "named"]);
        return ends.then_some((all + u64::from(n) * one / 60, j));
    }
    Some((all, i))
}

/// "10 minutes", "one and a half hours" or "an hour and a half": the seconds, the seconds in its
/// unit, and the place after it.
fn some_of(t: Text<'_>, i: usize) -> Option<(u64, u64, usize)> {
    let half = |j: usize| t.after(j, "and a half");
    let one_of_it = t.is(i, &["a", "an"]);
    let (hundredths, j) = if let Some((whole, part)) = t.low(i).split_once('.') {
        // "1.30 hours" may be an hour and a half.
        let part = match part {
            "25" => 25,
            "75" => 75,
            _ if part.len() == 1 => 10 * part.parse::<u64>().ok()?,
            _ => return None,
        };
        let whole = whole.parse::<u64>().ok().filter(|n| *n < 100_000)?;
        (whole * 100 + part, i + 1)
    } else if one_of_it {
        (100, i + 1)
    } else {
        let (n, j) = number(t, i)?;
        match half(j) {
            Some(k) => (u64::from(n) * 100 + 50, k),
            None => (u64::from(n) * 100, j),
        }
    };
    let j = t.skip(j, &["-"]);
    // "A second" is more often the second one.
    let one = unit(t.low(j)).filter(|one| *one > 1 || !one_of_it)?;
    let (hundredths, j) = match half(j + 1) {
        Some(k) => (hundredths + 50, k),
        None => (hundredths, j + 1),
    };
    let seconds = hundredths * one;
    (seconds % 100 == 0).then_some((seconds / 100, one, j))
}

// ------------------------------------------------------------------- times

/// A time as it was typed: an hour, and minutes after it or before it.
#[derive(Debug, Clone, Copy)]
struct Typed {
    hour: u8,
    minutes: i16,
    /// Both halves of the day are possible: in "8", but not in "8 pm", "07:00" or "20:00".
    either: bool,
    /// It can't be anything but a time, even without "at".
    clear: bool,
    /// "5 to 8", which may also be from five to eight.
    short: bool,
    midnight: bool,
}

impl Typed {
    fn new(hour: u32, minutes: i16, clear: bool) -> Option<Typed> {
        Some(Typed {
            hour: u8::try_from(hour).ok().filter(|h| *h < 24)?,
            minutes,
            either: (1..=12).contains(&hour),
            clear,
            short: false,
            midnight: false,
        })
    }
}

/// "8", "8:30", "8 pm", "half past 8", "eight thirty", "noon", and the place after it.
fn time(t: Text<'_>, i: usize) -> Option<(Typed, usize)> {
    for (words, hour) in [
        ("12 noon", 12),
        ("noon", 12),
        ("midday", 12),
        ("12 midnight", 0),
        ("midnight", 0),
    ] {
        if let Some(j) = t.after(i, words) {
            let at = Typed {
                either: false,
                midnight: hour == 0,
                ..Typed::new(hour, 0, true)?
            };
            return Some((at, j));
        }
    }
    let (mut at, j) = beside_the_hour(t, i).or_else(|| on_the_clock(t, i))?;
    // "At 10 minutes" is no time.
    if unit(t.low(t.skip(j, &["-"]))).is_some() {
        return None;
    }
    at.hour = match (t.low(j), at.hour) {
        ("am", 0..=12) => at.hour % 12,
        ("pm", 1..=12) => at.hour % 12 + 12,
        ("am" | "pm", _) => return None,
        _ => return Some((at, j)),
    };
    (at.either, at.clear) = (false, true);
    Some((at, j + 1))
}

/// "Half past 7", "a quarter to 8", "ten past seven", "5 minutes to 8".
fn beside_the_hour(t: Text<'_>, i: usize) -> Option<(Typed, usize)> {
    let start = t.skip(i, &["a"]);
    let (minutes, j, short) = if t.is(i, &["half"]) {
        (30, i + 1, true)
    } else if t.is(start, &["quarter"]) {
        (15, start + 1, false)
    } else {
        let (n @ 1..=59, j) = number(t, i)? else {
            return None;
        };
        let k = t.skip(j, &["minutes", "minute", "min", "mins"]);
        (n as i16, k, k == j)
    };
    let (minutes, short) = match t.low(j) {
        "past" | "after" => (minutes, false),
        // "8 to 9" is from eight to nine.
        "to" | "till" | "before" if !short || matches!(minutes, 5 | 10 | 20 | 25) => {
            (-minutes, short)
        }
        _ => return None,
    };
    let (hour, k) = number(t, j + 1)?;
    let mut at = Typed::new(hour, minutes, !short)?;
    at.short = short;
    at.either &= !t.low(j + 1).starts_with('0');
    Some((at, t.skip(k, &["o'clock", "oclock"])))
}

/// "8", "08:30", "8.30", "8 30", "eight thirty", "8 o'clock".
fn on_the_clock(t: Text<'_>, i: usize) -> Option<(Typed, usize)> {
    let w = t.low(i);
    let (hour, minutes, clear, j) = if let Some((hour, minutes)) = w.split_once([':', '.']) {
        if hour.len() > 2 || minutes.len() != 2 {
            return None;
        }
        let minutes = minutes.parse().ok()?;
        (hour.parse().ok()?, minutes, w.contains(':'), i + 1)
    } else {
        let (hour, j) = number(t, i)?;
        if t.is(j, &["o'clock", "oclock"]) {
            (hour, 0, true, j + 1)
        } else {
            let (minutes, j) = minutes_behind(t, j).unwrap_or((0, j));
            (hour, minutes, false, j)
        }
    };
    if minutes > 59 {
        return None;
    }
    let mut at = Typed::new(hour, minutes as i16, clear)?;
    at.either &= !w.starts_with('0');
    Some((at, j))
}

/// The 30 of "8 30", but not of "8, 30" or "8 30 minutes".
fn minutes_behind(t: Text<'_>, i: usize) -> Option<(u32, usize)> {
    let (n, j) = number(t, i)?;
    let two = n >= 10 || t.low(i).len() == 2;
    let counts = unit(t.low(t.skip(j, &["-"]))).is_some();
    (two && !t.0[i].apart && !counts).then_some((n, j))
}

// -------------------------------------------------------- days, dates, parts

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl Part {
    fn of(word: &str) -> Option<Part> {
        match word {
            "morning" => Some(Part::Morning),
            "afternoon" => Some(Part::Afternoon),
            "evening" => Some(Part::Evening),
            "night" => Some(Part::Night),
            _ => None,
        }
    }

    /// `minute`: of the day.
    fn has(self, minute: i16) -> bool {
        let hour = minute / 60;
        match self {
            Part::Morning => (1..12).contains(&hour),
            Part::Afternoon => (12..19).contains(&hour),
            Part::Evening => (16..24).contains(&hour),
            Part::Night => !(5..18).contains(&hour),
        }
    }
}

/// "in the morning", "at night", and the place after it.
fn part_at(t: Text<'_>, i: usize) -> Option<(Part, usize)> {
    if let Some(j) = t.after(i, "at night") {
        return Some((Part::Night, j));
    }
    let j = t.after(i, "in the")?;
    Some((Part::of(t.low(j))?, j + 1))
}

/// On which day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Every(Days),
    /// The next one of that name.
    Named(Weekday),
    /// So many days from today.
    Ahead(u64),
    Tonight,
    Date {
        day: u32,
        month: u32,
        year: Option<i32>,
    },
}

const DAYS: [(Weekday, &str, &[&str]); 7] = [
    (Weekday::Mon, "monday", &["mon"]),
    (Weekday::Tue, "tuesday", &["tue", "tues"]),
    (Weekday::Wed, "wednesday", &["wed", "weds"]),
    (Weekday::Thu, "thursday", &["thu", "thur", "thurs"]),
    (Weekday::Fri, "friday", &["fri"]),
    (Weekday::Sat, "saturday", &["sat"]),
    (Weekday::Sun, "sunday", &["sun"]),
];
const MONTHS: &str = "january february march april may june july august september october \
                      november december";

/// How a day's name was typed: "Friday", "Fridays" or "Fri".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    One,
    Many,
    Short,
}

/// A day, and how its name was typed.
type DayName = (Weekday, Form);

fn day_name(word: &str) -> Option<DayName> {
    DAYS.iter().find_map(|(day, name, short)| {
        let form = match word.strip_prefix(name) {
            Some("") => Form::One,
            Some("s") => Form::Many,
            _ if short.contains(&word) => Form::Short,
            _ => return None,
        };
        Some((*day, form))
    })
}

fn month(word: &str) -> Option<u32> {
    (1..).zip(MONTHS.split(' ')).find_map(|(n, name)| {
        (word == name || (word.len() == 3 && name.starts_with(word)) || word == "sept" && n == 9)
            .then_some(n)
    })
}

fn bit(day: Weekday) -> u8 {
    1 << day.num_days_from_monday()
}

fn is_tomorrow(word: &str) -> bool {
    matches!(word, "tomorrow" | "tommorow" | "tomoro" | "tmrw" | "tmr") || is_slip(word, "tomorrow")
}

/// "every day", "on Saturdays", "Monday to Friday", "tomorrow", "24 December", with a part of the
/// day behind it ("tomorrow morning") or "for" before it, and the place after it.
fn when(t: Text<'_>, i: usize) -> Option<(When, Option<Part>, usize)> {
    let (what, j) = on_days(t, t.skip(i, &["for"]))?;
    let part = Part::of(t.low(j));
    Some((what, part, j + usize::from(part.is_some())))
}

fn on_days(t: Text<'_>, i: usize) -> Option<(When, usize)> {
    let next_is_part = Part::of(t.low(i + 1)).is_some();
    if t.is(i, &["every", "each"]) {
        let j = i + 1;
        return if next_is_part {
            Some((When::Every(Days::EVERY), j))
        } else if t.is(j, &["day"]) {
            Some((When::Every(Days::EVERY), j + 1))
        } else if let Some(k) = t.after_any(j, &["weekday", "week day", "working day"]) {
            Some((When::Every(Days::WEEKDAYS), k))
        } else if t.is(j, &["weekend"]) {
            Some((When::Every(Days::WEEKENDS), j + 1))
        } else {
            named_days(t, j).map(|(days, _, k)| (When::Every(days), k))
        };
    }
    if let Some(j) = t.after_any(i, &["the day after tomorrow", "day after tomorrow"]) {
        return Some((When::Ahead(2), j));
    }
    let one_word = match t.low(i) {
        "daily" | "everyday" => Some(When::Every(Days::EVERY)),
        "today" => Some(When::Ahead(0)),
        "this" if next_is_part => Some(When::Ahead(0)),
        "tonight" | "tonite" => Some(When::Tonight),
        word if is_tomorrow(word) => Some(When::Ahead(1)),
        _ => None,
    };
    if let Some(what) = one_word {
        return Some((what, i + 1));
    }

    let led = t.is(i, &["on", "this"]);
    let j = t.skip(i, &["on", "this", "at", "from"]);
    if let Some(k) = t.after_any(j, &["weekdays", "week days", "working days", "workdays"]) {
        return Some((When::Every(Days::WEEKDAYS), k));
    }
    if t.is(j, &["weekends"]) {
        return Some((When::Every(Days::WEEKENDS), j + 1));
    }
    if t.is(i, &["at"]) {
        return None;
    }
    if let Some((days, single, k)) = named_days(t, j) {
        // "Sat" and "sun" are also words, so what follows has to fit.
        let fits = led
            || k == t.len()
            || t.is(k, &["at"])
            || t.is_digits(k)
            || Part::of(t.low(k)).is_some();
        let what = match single {
            // "This Monday and Thursday" isn't every week.
            None if t.is(i, &["this"]) => return None,
            None => When::Every(days),
            Some(_) if t.is(i, &["from"]) => return None,
            Some((_, Form::Many)) => When::Every(days),
            Some((_, Form::Short)) if !fits => return None,
            Some((day, _)) => When::Named(day),
        };
        return Some((what, k));
    }
    if t.is(i, &["from"]) {
        return None;
    }
    date(t, j)
}

/// "Monday", "mon, wed and fri" or "Monday to Friday", and the place after it. A single one also
/// as it was typed.
fn named_days(t: Text<'_>, i: usize) -> Option<(Days, Option<DayName>, usize)> {
    let first = day_name(t.low(i))?;
    if t.is(i + 1, &["-", "to", "through", "thru", "till", "until"])
        && let Some((last, _)) = day_name(t.low(i + 2))
    {
        let (mut day, mut days) = (first.0, bit(first.0));
        while day != last {
            day = day.succ();
            days |= bit(day);
        }
        return Some((Days(days), None, i + 3));
    }
    let (mut days, mut single, mut i) = (bit(first.0), Some(first), i + 1);
    while let j = t.skip(i, &["and"])
        && let Some((day, _)) = day_name(t.low(j))
    {
        days |= bit(day);
        (single, i) = (None, j + 1);
    }
    Some((Days(days), single, i))
}

/// "24 December", "the 24th of December", "Dec 24", with or without a year.
fn date(t: Text<'_>, i: usize) -> Option<(When, usize)> {
    let day = |j: usize| {
        let (n @ 1..=31, j) = number(t, j)? else {
            return None;
        };
        Some((n, t.skip(j, &["st", "nd", "rd", "th"])))
    };
    let (day, month, j) = if let Some(month) = month(t.low(i)) {
        let (day, j) = day(i + 1)?;
        (day, month, j)
    } else {
        let (day, j) = day(t.skip(i, &["the"]))?;
        let j = t.skip(j, &["of"]);
        (day, month(t.low(j))?, j + 1)
    };
    let year = number(t, j).filter(|(n, _)| (2000..3000).contains(n));
    let j = year.map_or(j, |(_, k)| k);
    let year = year.map(|(n, _)| n as i32);
    Some((When::Date { day, month, year }, j))
}

// ---------------------------------------------------------- the time words

/// The time words of a sentence.
#[derive(Debug, Default)]
struct Block {
    time: Option<Typed>,
    /// The time is a number alone, without "at": "8 tomorrow".
    bare: bool,
    when: Option<When>,
    part: Option<Part>,
    /// In seconds.
    length: Option<u64>,
    /// The sentence began with "wake me" or "set an alarm".
    wakes: bool,
}

impl Block {
    /// Takes in what stands at `i`, if those are time words that still have a place here. Gives
    /// the place after them.
    fn take(&mut self, t: Text<'_>, i: usize) -> Option<usize> {
        if self.length.is_some() {
            return None;
        }
        let empty = self.time.is_none() && self.when.is_none() && self.part.is_none();
        if empty && beside_the_hour(t, i).is_none() {
            // "A timer of 10 minutes", but not "a third of 10 minutes".
            let j = t.skip(i, &["in", "after", "for"]);
            let j = if i == 0 { t.skip(j, &["of", "to"]) } else { j };
            if let Some((seconds, j)) = length(t, j) {
                self.length = Some(seconds);
                return Some(t.after(j, "from now").unwrap_or(j));
            }
        }
        if self.part.is_none()
            && let Some((part, j)) = part_at(t, i)
        {
            self.part = Some(part);
            return Some(j);
        }
        if self.when.is_none()
            && let Some((what, part, j)) = when(t, i)
            && (part.is_none() || self.part.is_none())
        {
            self.when = Some(what);
            self.part = self.part.or(part);
            return Some(j);
        }
        if self.time.is_some() {
            return None;
        }
        // "Wake me 7", "alarm for 7".
        let asked = self.wakes && i == 0;
        let led = t.is(i, &["at"]) || (asked && t.is(i, &["for", "to"]));
        let (at, j) = time(t, i + usize::from(led))?;
        // "8 tomorrow" is a time. "Dinner for 8" isn't.
        let day_beside = self.when.is_some() || when(t, j).is_some() || part_at(t, j).is_some();
        let sure = led || asked || at.clear;
        if !(sure || day_beside) || (at.short && !self.wakes) {
            return None;
        }
        self.bare = !sure;
        self.time = Some(at);
        Some(j)
    }
}

// -------------------------------------------------------------- beginnings

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Thing {
    Alarm,
    Timer,
}

fn thing(word: &str) -> Option<Thing> {
    match word {
        "alarm" => Some(Thing::Alarm),
        "timer" => Some(Thing::Timer),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beginning {
    None,
    Wake,
    Remind,
    Thing(Thing),
}

const WAKE: &[&str] = &[
    "wake me up",
    "wake us up",
    "wake me",
    "wake us",
    "wake up",
    "get me up",
];
const REMIND: &[&str] = &[
    "remind me",
    "remind us",
    "don't forget",
    "dont forget",
    "don't let me forget",
];

/// How the sentence begins, and the place after that.
fn beginning(t: Text<'_>) -> (Beginning, usize) {
    if let Some(j) = t.after_any(0, WAKE) {
        return (Beginning::Wake, j);
    }
    if let Some(j) = t.after_any(0, REMIND) {
        return (Beginning::Remind, j);
    }
    let verb = t.is(0, &["set", "start", "add", "make", "create"]);
    let mut j = usize::from(verb);
    while t.is(j, &["a", "an", "the", "my", "new", "another"]) {
        j += 1;
    }
    if let Some(what) = thing(t.low(j)) {
        return (Beginning::Thing(what), j + 1);
    }
    // "Set a daily alarm", "a 10 minute nap", "set 10 minutes". But "make tea at 4" is a name, and
    // "add 10 minutes" isn't for a new timer.
    let things = (j..t.len()).any(|k| thing(t.low(k)).is_some());
    let times = !t.is(0, &["add", "make", "create"]) && Block::default().take(t, j).is_some();
    (Beginning::None, if things || times { j } else { 0 })
}

/// Cuts off "please" and the like. True when it was asked politely, as a question.
fn be_direct(all: &mut Vec<Word>) -> bool {
    let mut question = false;
    loop {
        let t = Text(all);
        let polite = t.after_any(0, &["can you", "could you", "would you", "will you"]);
        question |= polite.is_some();
        let other = [
            "please", "ok", "okay", "hey", "give me", "i need", "i want", "i'd like",
        ];
        match polite.or_else(|| t.after_any(0, &other)) {
            Some(j) => drop(all.drain(..j)),
            None => break,
        }
    }
    loop {
        let t = Text(all);
        let end = ["please", "thanks", "thank you", "sharp", "exactly"]
            .iter()
            .filter_map(|p| t.len().checked_sub(p.split(' ').count()).zip(Some(p)))
            .find(|(i, p)| t.after(*i, p).is_some());
        match end {
            Some((i, _)) => all.truncate(i),
            None => return question,
        }
    }
}

// ------------------------------------------------------------------- names

/// With one of these, a sentence says more than is understood here.
const NOT_IN_A_NAME: &str = "\
    no not don't dont doesn't won't never every each until till instead yesterday ago later once \
    twice times only just day days weekday week weeks weekly weekend month months monthly year \
    years yearly hourly biweekly fortnightly alternate alternating excluding starting mornings \
    afternoons evenings nights alarm alarms timer timers am pm ish";
/// A question, a change to something that is there already, or a word that belongs to the time.
const NOT_FIRST: &str = "\
    what what's whats when where who why how which is are does did was should could can will \
    cancel delete snooze dismiss disable undo silence skip and or but if unless except past with \
    without using by from before after around between since during within than then";
/// Something is missing behind these, or they belong to the time.
const NOT_AT_THE_END: &str = "\
    a an the my another new some to for at on in of and or with from by before after around \
    about between past since than this that is as next last first second third fourth fifth \
    early earlier more longer extra add set start make create - /";
/// Orders, when they stand alone, or with a word for the alarm itself.
const ORDERS: &str = "\
    stop clear remove pause resume turn switch mute move change edit rename end kill shut reset \
    check show list find see push postpone extend make set off on";
const POINTERS: &str = "it that this them all everything one";
/// Time zones. Behind the time, a name that is one says that the time is another place's.
const ZONES: &str = "\
    utc gmt est edt cst cdt mst mdt pst pdt akst akdt hst bst ist cet cest eet eest wet msk jst \
    kst hkt sgt aest aedt acst acdt awst nzst nzdt pacific eastern central mountain atlantic";
/// What may follow a zone: "Pacific standard", "GMT+1".
const WITH_A_ZONE: &str = "standard daylight summer winter and -";

/// The words of the name in `t`, without the ones that lead to it. `None` when they aren't just a
/// name. `named_thing`: "alarm" or "timer" stood somewhere in the sentence. `behind`: the name
/// comes after the time.
fn name<'a>(
    mut t: Text<'a>,
    how: Beginning,
    block: &Block,
    named_thing: bool,
    behind: bool,
) -> Option<Text<'a>> {
    let counts = |t: Text<'_>, i: usize| t.is_digits(i) || number(t, i).is_some();
    // "8 am - yoga". But "yoga 8 - 9 am" is from eight to nine.
    while t.is(0, &["-"]) && !counts(t, 1) {
        t = Text(&t.0[1..]);
    }
    while let Some(end) = t.len().checked_sub(1)
        && t.is(end, &["-"])
        && !(end > 0 && counts(t, end - 1))
    {
        t = Text(&t.0[..end]);
    }

    let lead = t
        .after_any(0, &["for", "to", "about", "called", "named"])
        .or_else(|| {
            t.after_any(0, &["of", "that"])
                .filter(|_| how == Beginning::Remind)
        });
    // "Wake me gently at 7", "room 8 tomorrow".
    if lead.is_none() && (how == Beginning::Wake || block.bare) {
        return None;
    }
    if let Some(j) = lead {
        let articles = t.is(0, &["for", "about", "of"]);
        t = Text(&t.0[j..]);
        while articles && t.is(0, &["a", "an", "the", "my", "some"]) {
            t = Text(&t.0[1..]);
        }
    }

    let end = t.len().checked_sub(1)?;
    let all = || 0..=end;
    let letters = |w: &Word| w.low.chars().any(|c| c.is_alphabetic() || !c.is_ascii());
    let order = among(t.low(0), ORDERS) && (named_thing || end == 0 || among(t.low(1), POINTERS));
    let refused = !t.0.iter().any(letters)
        || all().any(|i| among(t.low(i), NOT_IN_A_NAME) || belongs_to_the_time(t, i))
        || among(t.low(0), NOT_FIRST)
        || among(t.low(end), NOT_AT_THE_END)
        || t.after_any(0, &["do i", "do we", "do you"]).is_some()
        || order
        // "In January", "on Christmas". But a cake can be "in the oven" for ten minutes.
        || (block.length.is_none() && t.is(0, &["in", "on", "at"]))
        // "8 am London time", "at 7 UTC", "9 am GMT+1": another place's time. ("Tea time at 4" is
        // a name.)
        || (behind && (t.is(end, &["time"]) || is_a_zone(t)))
        // "Rice and 5 for eggs", "yoga 7/8", "the 24th".
        || all().any(|i| {
            let joined = |j| among(t.low(j), "for at on in and or to - / st nd rd th");
            number(t, i).is_some_and(|(_, j)| joined(j))
        });
    (!refused).then_some(t)
}

/// Whether `t` names a time zone: "Pacific", "UTC", "Pacific standard", "GMT+1".
fn is_a_zone(t: Text<'_>) -> bool {
    let with = |i: usize| among(t.low(i), ZONES) || among(t.low(i), WITH_A_ZONE) || t.is_digits(i);
    among(t.low(0), ZONES) && (1..t.len()).all(with)
}

/// Whether a time, a length or a day begins at `i`, also one with a typing slip.
fn belongs_to_the_time(t: Text<'_>, i: usize) -> bool {
    let word = t.low(i);
    let day = |name: &str| is_slip(word, name) || is_slip(word, &format!("{name}s"));
    Block::default().take(t, i).is_some()
        || day_name(word).is_some()
        || DAYS.iter().any(|(_, name, _)| day(name))
        || matches!(word, "wensday" | "wendsday")
        || (month(word).is_some() && i > 0 && t.is(i - 1, &["of", "in"]))
}

/// The name as it was typed, on one line and with a capital letter.
fn as_typed(t: Text<'_>, said: &str) -> String {
    let (Some(first), Some(last)) = (t.0.first(), t.0.last()) else {
        return String::new();
    };
    let words: Vec<&str> = said[first.at.start..last.at.end]
        .split_whitespace()
        .collect();
    let name = words.join(" ");
    let mut letters = name.chars();
    letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect()
}

// ------------------------------------------------------------ the sentence

/// What `said` asks for. `h12`: the person reads times as "3:20 PM".
pub fn understand<Z: TimeZone>(
    said: &str,
    h12: bool,
    now: DateTime<Utc>,
    zone: &Z,
) -> Result<Asked, NotClear> {
    understand_in(said, h12, now, zone, None)
}

/// The same, with the answer to [`NotClear::MorningOrEvening`] or [`NotClear::NoonOrMidnight`]:
/// `half` is the half of the day the person chose for an hour that could be either.
pub fn understand_in<Z: TimeZone>(
    said: &str,
    h12: bool,
    now: DateTime<Utc>,
    zone: &Z,
    half: Option<Half>,
) -> Result<Asked, NotClear> {
    if said.chars().count() > MAX_SENTENCE {
        return Err(NotClear::Unknown);
    }
    let mut all = words(said);
    let question = be_direct(&mut all);
    if said.contains('?') && !question {
        return Err(NotClear::Unknown);
    }
    let (how, start) = beginning(Text(&all));
    all.drain(..start);

    // "Rice timer 10 minutes", "7 am alarm for yoga".
    let on_the_way = all.iter().position(|w| thing(&w.low).is_some());
    let what = match (how, on_the_way) {
        (Beginning::Wake | Beginning::Thing(_), Some(_)) => return Err(NotClear::Unknown),
        (Beginning::Wake, None) => Some(Thing::Alarm),
        (Beginning::Thing(what), None) => Some(what),
        (_, Some(i)) => thing(&all.remove(i).low),
        _ => None,
    };

    // The time words, and the one name beside them.
    let text = Text(&all);
    let mut block = Block {
        wakes: matches!(how, Beginning::Wake | Beginning::Thing(Thing::Alarm)),
        ..Block::default()
    };
    let mut rest: Option<Range<usize>> = None;
    let mut behind = false;
    let mut i = 0;
    while i < text.len() {
        if let Some(j) = block.take(text, i) {
            i = j;
            continue;
        }
        match &mut rest {
            Some(words) if words.end == i => words.end += 1,
            Some(_) => return Err(NotClear::Unknown),
            None => {
                rest = Some(i..i + 1);
                behind = block.time.is_some();
            }
        }
        i += 1;
    }
    let thing_named = on_the_way.is_some();
    let mut rest = match rest {
        Some(words) => {
            let words = Text(&all[words]);
            name(words, how, &block, thing_named, behind).ok_or(NotClear::Unknown)?
        }
        None => Text(&[]),
    };
    // "Set an alarm to wake me up at 7", "I need to wake up at 6:30": as if it began with that.
    let mut woken = how == Beginning::Wake;
    if let Some(j) = rest.after_any(0, WAKE) {
        woken = true;
        rest = Text(&rest.0[j..]);
        if rest.len() > 0 {
            let how = Beginning::Wake;
            rest = name(rest, how, &block, thing_named, behind).ok_or(NotClear::Unknown)?;
        }
    }
    let what = match what {
        // Being woken is an alarm, never a timer.
        Some(Thing::Timer) if woken => return Err(NotClear::Unknown),
        _ if woken => Some(Thing::Alarm),
        what => what,
    };
    let title = match as_typed(rest, said) {
        none if none.is_empty() && woken => WAKE_UP.to_owned(),
        title => title,
    };

    if block.length == Some(0) {
        return Err(NotClear::Unknown);
    }
    if let Some(seconds) = block.length {
        if what != Some(Thing::Alarm) {
            let seconds = u32::try_from(seconds).map_err(|_| NotClear::Unknown)?;
            return Ok(Asked::Timer {
                seconds,
                name: title,
            });
        }
        // "Wake me in 20 minutes" has to be heard even when the sound is off, so it is an alarm.
        // It rings at the next full minute, never too early.
        let ahead = Some(seconds).filter(|s| *s <= MAX_AHEAD_S);
        let ahead = TimeDelta::seconds(ahead.ok_or(NotClear::Unknown)? as i64);
        let due = now + ahead;
        let mut at = (due + TimeDelta::milliseconds(59_999)).with_timezone(zone);
        // When summer time ends the clock shows an hour twice, and an alarm rings at the first of
        // the two: in the second one it waits for the first minute after them.
        for _ in 0..MAX_GAP_MINUTES {
            let rings = instant(at.date_naive(), at.hour() as u8, at.minute() as u8, zone);
            if rings.is_none_or(|t| t >= due) {
                break;
            }
            at += TimeDelta::minutes(1);
        }
        return Ok(Asked::Alarm(AlarmEdit {
            id: None,
            hour: at.hour() as u8,
            minute: at.minute() as u8,
            days: Days::ONCE,
            date: Some(at.date_naive()),
            name: title,
            on: true,
        }));
    }
    let Some(at) = block.time.filter(|_| what != Some(Thing::Timer)) else {
        return Err(NotClear::Unknown);
    };
    // "Evening walk at 7" isn't at seven in the morning.
    let part = block.part.or_else(|| {
        let said = rest.0.iter().find_map(|w| Part::of(&w.low));
        said.filter(|_| at.either)
    });
    let (minute, days, date) = place_it(at, &block, part, woken, h12, half, now, zone)?;
    Ok(Asked::Alarm(AlarmEdit {
        id: None,
        hour: (minute / 60) as u8,
        minute: (minute % 60) as u8,
        days,
        date,
        name: title,
        on: true,
    }))
}

/// The minute of the day, on which days, and the date when it rings once.
type Rings = (i16, Days, Option<NaiveDate>);

/// When what was typed rings.
#[allow(clippy::too_many_arguments)]
fn place_it<Z: TimeZone>(
    at: Typed,
    block: &Block,
    part: Option<Part>,
    wake: bool,
    h12: bool,
    half: Option<Half>,
    now: DateTime<Utc>,
    zone: &Z,
) -> Result<Rings, NotClear> {
    let tonight = (block.when == Some(When::Tonight)).then_some(Part::Night);
    let part = part.or(tonight);
    let hour = i16::from(at.hour);
    let hours = if at.either && (h12 || part.is_some()) {
        vec![hour % 12, hour % 12 + 12]
    } else {
        vec![hour]
    };
    let mut minutes: Vec<i16> = hours
        .iter()
        .map(|h| (h * 60 + at.minutes).rem_euclid(24 * 60))
        .filter(|m| part.is_none_or(|p| p.has(*m)))
        .collect();
    // Asked once the rest is known to be clear: "31 November at 8" is no question about the hour.
    let mut ask = None;
    if minutes.len() == 2 {
        if let Some(half) = half {
            minutes.retain(|m| half.has(*m));
        } else if minutes[0] / 60 % 12 == 0 {
            ask = Some(NotClear::NoonOrMidnight);
        } else if wake {
            // "Wake me at 8" is always the morning.
            minutes.retain(|m| *m < 12 * 60);
        } else {
            // "Weekdays at 7" typed at 10 in the morning: a guess would be wrong half the time.
            ask = Some(NotClear::MorningOrEvening);
        }
    }

    let today = now.with_timezone(zone).date_naive();
    let one_day = !matches!(
        block.when,
        None | Some(When::Tonight | When::Every(Days::EVERY))
    );
    let mut best: Option<((bool, DateTime<Utc>), Rings)> = None;
    for minute in minutes {
        let small_hours = minute < 5 * 60;
        // A night belongs to two days: "Friday at midnight" may be either.
        if small_hours && one_day && (at.midnight || part == Some(Part::Night)) {
            return Err(NotClear::Unknown);
        }
        let clock = ((minute / 60) as u8, (minute % 60) as u8);
        let on = |d: NaiveDate| instant(d, clock.0, clock.1, zone);
        let (days, date) = match block.when {
            Some(When::Every(days)) => (days, None),
            Some(When::Tonight) if !small_hours => (Days::ONCE, Some(today)),
            None | Some(When::Tonight) => (Days::ONCE, None),
            Some(When::Named(day)) => {
                let mut week = today.iter_days().take(8);
                let next = week.find(|d| d.weekday() == day && on(*d).is_some_and(|t| t > now));
                (Days::ONCE, Some(next.ok_or(NotClear::Unknown)?))
            }
            Some(When::Ahead(n)) => {
                let date = today.checked_add_days(Later::new(n));
                (Days::ONCE, Some(date.ok_or(NotClear::Unknown)?))
            }
            Some(When::Date { day, month, year }) => {
                // Nine years hold a 29 February.
                let mut years = year.map_or(today.year()..=today.year() + 8, |y| y..=y);
                let date = years.find_map(|y| {
                    NaiveDate::from_ymd_opt(y, month, day).filter(|d| year.is_some() || *d >= today)
                });
                (Days::ONCE, Some(date.ok_or(NotClear::Unknown)?))
            }
        };
        let next = if days.is_once() {
            date.or_else(|| day_for(clock.0, clock.1, None, now, zone))
                .and_then(on)
        } else {
            let alarm = Alarm {
                id: 0,
                hour: clock.0,
                minute: clock.1,
                days,
                date: None,
                name: String::new(),
                on: true,
                done: false,
                after: now,
                snoozed: None,
            };
            alarm.next(now, zone)
        };
        // Whichever comes next. What has passed today is the keeper's to refuse.
        if let Some(order) = next.map(|next| (next <= now, next))
            && best.is_none_or(|(first, _)| order < first)
        {
            best = Some((order, (minute, days, date)));
        }
    }
    let rings = best.map(|(_, rings)| rings).ok_or(NotClear::Unknown)?;
    ask.map_or(Ok(rings), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Kolkata;

    /// Kolkata, on a day of December 2026. The 17th is a Thursday.
    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        let shown = Kolkata.with_ymd_and_hms(2026, 12, day, hour, minute, 0);
        shown.unwrap().to_utc()
    }

    /// What was understood, short enough for a table: "600 s, Rice", "8:00 Fri 18 Dec, Wake up",
    /// "8:30 M-W----, Gym"; "7:00 next" is the next time the clock shows it. "?" is what isn't
    /// understood, "12?" the question about noon and "am/pm?" the one about the half of the day.
    fn short_at(said: &str, h12: bool, now: DateTime<Utc>) -> String {
        short_in(said, h12, now, None)
    }

    /// The same, with the person's answer to the question.
    fn short_in(said: &str, h12: bool, now: DateTime<Utc>, half: Option<Half>) -> String {
        let (what, name) = match understand_in(said, h12, now, &Kolkata, half) {
            Err(NotClear::Unknown) => return "?".to_owned(),
            Err(NotClear::NoonOrMidnight) => return "12?".to_owned(),
            Err(NotClear::MorningOrEvening) => return "am/pm?".to_owned(),
            Ok(Asked::Timer { seconds, name }) => (format!("{seconds} s"), name),
            Ok(Asked::Alarm(a)) => {
                assert!(a.id.is_none() && a.on, "{said}");
                let on = match a.date {
                    Some(d) if a.days.is_once() => d.format("%a %-d %b").to_string(),
                    None if a.days.is_once() => "next".to_owned(),
                    None => "MTWTFSS"
                        .chars()
                        .zip(0..)
                        .map(|(c, day)| if a.days.has(day) { c } else { '-' })
                        .collect(),
                    Some(_) => panic!("{said}: days and a date"),
                };
                (format!("{}:{:02} {on}", a.hour, a.minute), a.name)
            }
        };
        if name.is_empty() {
            what
        } else {
            format!("{what}, {name}")
        }
    }

    /// On Thursday 17 December at 21:48.
    fn short(said: &str, h12: bool) -> String {
        short_at(said, h12, at(17, 21, 48))
    }

    /// Looks at the whole table before it complains. A 12-hour clock may ask which half of the day
    /// is meant instead, and then means the same with the half the 24-hour clock took.
    fn all_mean(table: &[(&str, &str)]) {
        let mut wrong = Vec::new();
        for (said, wanted) in table {
            for h12 in [false, true] {
                let mut got = short(said, h12);
                if h12 && got == "am/pm?" {
                    let hour: u32 = wanted.split(':').next().unwrap().parse().unwrap();
                    let half = if hour < 12 { Half::Am } else { Half::Pm };
                    got = short_in(said, true, at(17, 21, 48), Some(half));
                }
                if got != *wanted {
                    let clock = if h12 { 12 } else { 24 };
                    wrong.push(format!("{clock}h {said:?}: got {got:?}, want {wanted:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The same, where a 24-hour and a 12-hour clock don't mean the same.
    fn each_means(table: &[(&str, &str, &str)]) {
        let mut wrong = Vec::new();
        for (said, h24, h12) in table {
            for (clock, wanted) in [(24, h24), (12, h12)] {
                let got = short(said, clock == 12);
                if got != **wanted {
                    wrong.push(format!("{clock}h {said:?}: got {got:?}, want {wanted:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn the_examples_on_the_screen() {
        all_mean(&[
            ("Wake me at 8 tomorrow", "8:00 Fri 18 Dec, Wake up"),
            ("yoga on Saturdays at 8:30", "8:30 -----S-, Yoga"),
            ("10 minutes for rice", "600 s, Rice"),
            ("Set a timer for 10 minutes", "600 s"),
            ("wake me at 7", "7:00 next, Wake up"),
        ]);
    }

    /// The assistant hands these over, and has no other way to understand them without a network.
    /// Its own test (`clock::gate` in `core/pikko-agent`) reads the same list.
    #[test]
    fn what_the_assistant_hands_over() {
        #[derive(serde::Deserialize)]
        struct Sentences {
            set: Vec<String>,
            set_unclear: Vec<String>,
        }
        let all: Sentences = serde_json::from_str(include_str!(
            "../../../../core/pikko-agent/tests/data/clock_sentences.json"
        ))
        .expect("the list");
        assert!(all.set.len() > 30 && !all.set_unclear.is_empty());
        let mut wrong = Vec::new();
        for h12 in [false, true] {
            let clear = |said: &String| short(said, h12) != "?";
            wrong.extend(all.set.iter().filter(|said| !clear(said)));
            wrong.extend(all.set_unclear.iter().filter(|said| clear(said)));
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn for_a_day() {
        all_mean(&[
            ("set an alarm for tomorrow at 7", "7:00 Fri 18 Dec"),
            ("set an alarm for monday at 6:30", "6:30 Mon 21 Dec"),
            ("set an alarm for weekdays at 7", "7:00 MTWTF--"),
            ("alarm for every day at 6", "6:00 MTWTFSS"),
            ("alarm for tomorrow morning at 8", "8:00 Fri 18 Dec"),
            ("8 am for friday prayers", "8:00 Fri 18 Dec, Prayers"),
            ("set the timer to 10 minutes", "600 s"),
            ("10 minutes for friday", "?"),
            ("dinner for 8 for 2 days", "?"),
        ]);
    }

    #[test]
    fn lengths() {
        all_mean(&[
            ("10 minutes", "600 s"),
            ("10 min", "600 s"),
            ("10min", "600 s"),
            ("5m", "300 s"),
            ("90 seconds", "90 s"),
            ("1 hour", "3600 s"),
            ("1h30", "5400 s"),
            ("1h 30m", "5400 s"),
            ("1 hour 30", "5400 s"),
            ("1m30", "90 s"),
            ("an hour", "3600 s"),
            ("an hour and a half", "5400 s"),
            ("one and a half hours", "5400 s"),
            ("2.5 hours", "9000 s"),
            ("0.5 hours", "1800 s"),
            ("half an hour", "1800 s"),
            ("half a minute", "30 s"),
            ("a quarter of an hour", "900 s"),
            ("three quarters of an hour", "2700 s"),
            ("twenty-five minutes", "1500 s"),
            ("Ten Minutes", "600 s"),
            ("2 hours 10 minutes and 5 seconds", "7805 s"),
            ("10 mintues", "600 s"),
            ("10 minutes please", "600 s"),
            ("ten minutes from now", "600 s"),
        ]);
    }

    #[test]
    fn timers_with_a_name() {
        all_mean(&[
            ("10 minute rice timer", "600 s, Rice"),
            ("rice timer 10 minutes", "600 s, Rice"),
            ("set a rice timer for 10 minutes", "600 s, Rice"),
            ("pizza: 12 min", "720 s, Pizza"),
            ("20-minute nap", "1200 s, Nap"),
            ("in 20 minutes call mum", "1200 s, Call mum"),
            ("remind me in 20 minutes to call mum", "1200 s, Call mum"),
            ("remind me to call mum in 20 minutes", "1200 s, Call mum"),
            ("start a 5 minute timer", "300 s"),
            ("a timer of 10 minutes", "600 s"),
            ("set 10 minutes", "600 s"),
            ("15 minutes in the oven", "900 s, In the oven"),
            (
                "timer for 10 minutes called Tea & cake",
                "600 s, Tea & cake",
            ),
            ("10 minutes for 2 eggs", "600 s, 2 eggs"),
            ("10 minutes, 12 eggs", "600 s, 12 eggs"),
            ("10 minutes for the rice", "600 s, Rice"),
            ("10 minutes 🍚", "600 s, 🍚"),
            ("10 minutes für Nudeln", "600 s, Für Nudeln"),
            (
                "10 minutes for  <b>rice</b>\tand  beans",
                "600 s, <b>rice</b> and beans",
            ),
        ]);
    }

    #[test]
    fn times() {
        all_mean(&[
            ("7am", "7:00 next"),
            ("7 a.m.", "7:00 next"),
            ("7:30 pm", "19:30 next"),
            ("12 am", "0:00 next"),
            ("12 pm", "12:00 next"),
            ("07:00", "7:00 next"),
            ("20:15 dinner", "20:15 next, Dinner"),
            ("noon", "12:00 next"),
            ("midnight", "0:00 next"),
            ("at seven thirty am", "7:30 next"),
            ("at 7.30 am", "7:30 next"),
            ("tonight at 11", "23:00 Thu 17 Dec"),
            ("tonight at 1", "1:00 next"),
            ("8 in the evening", "20:00 next"),
            ("8 in the morning", "8:00 next"),
            ("3 in the afternoon", "15:00 next"),
            ("at 10 at night", "22:00 next"),
            ("tomorrow morning at 8", "8:00 Fri 18 Dec"),
            ("tomorrow evening at 8", "20:00 Fri 18 Dec"),
            ("8 o'clock tomorrow", "8:00 Fri 18 Dec"),
            ("8 o’clock tomorrow", "8:00 Fri 18 Dec"),
        ]);
    }

    #[test]
    fn days_and_dates() {
        all_mean(&[
            ("every day at 6", "6:00 MTWTFSS"),
            ("weekdays at 7", "7:00 MTWTF--"),
            ("monday to friday at 7", "7:00 MTWTF--"),
            ("from monday to friday at 7", "7:00 MTWTF--"),
            ("mon-fri 7am", "7:00 MTWTF--"),
            ("friday to monday at 7", "7:00 M---FSS"),
            ("mon, wed and fri 6:30 gym", "6:30 M-W-F--, Gym"),
            ("gym mon, wed & fri 6:30", "6:30 M-W-F--, Gym"),
            ("weekends at 9", "9:00 -----SS"),
            ("every saturday at 9", "9:00 -----S-"),
            ("saturdays at 9", "9:00 -----S-"),
            ("every morning at 7", "7:00 MTWTFSS"),
            ("every evening at 7", "19:00 MTWTFSS"),
            ("daily standup at 9:30", "9:30 MTWTFSS, Standup"),
            ("on friday at 10", "10:00 Fri 18 Dec"),
            ("friday at 10", "10:00 Fri 18 Dec"),
            ("this friday at 10", "10:00 Fri 18 Dec"),
            ("tommorow at 8", "8:00 Fri 18 Dec"),
            ("day after tomorrow at 9", "9:00 Sat 19 Dec"),
            ("the day after tomorrow at 9", "9:00 Sat 19 Dec"),
            ("24 december at 8", "8:00 Thu 24 Dec"),
            ("on the 24th of December at 8", "8:00 Thu 24 Dec"),
            ("dec 24 at 8", "8:00 Thu 24 Dec"),
            ("december 24th 2026 at 8", "8:00 Thu 24 Dec"),
            // This year's has passed.
            ("1 january at 8", "8:00 Fri 1 Jan"),
            ("1 december at 8", "8:00 Wed 1 Dec"),
            // 2028 is the next year that has one.
            ("29 february at 8", "8:00 Tue 29 Feb"),
        ]);
    }

    #[test]
    fn being_woken_is_an_alarm_never_a_timer() {
        all_mean(&[
            ("wake me up at half past 7", "7:30 next, Wake up"),
            ("wake me at 10 to 8", "7:50 next, Wake up"),
            ("wake me at a quarter to 8", "7:45 next, Wake up"),
            ("wake me at 7 for school", "7:00 next, School"),
            ("wake me 7", "7:00 next, Wake up"),
            ("wake me at 7 every weekday", "7:00 MTWTF--, Wake up"),
            ("can you wake me at 7?", "7:00 next, Wake up"),
            ("please wake me up at 7 thanks", "7:00 next, Wake up"),
            // The full minute after it, so it is never too early.
            ("wake me in 20 minutes", "22:08 Thu 17 Dec, Wake up"),
            ("wake me in 8 hours", "5:48 Fri 18 Dec, Wake up"),
            ("alarm in 2 hours", "23:48 Thu 17 Dec"),
            // Further on in the sentence.
            ("I need to wake up in 8 hours", "5:48 Fri 18 Dec, Wake up"),
            (
                "set an alarm to wake me in 8 hours",
                "5:48 Fri 18 Dec, Wake up",
            ),
            (
                "set an alarm to wake me up for school at 7",
                "7:00 next, School",
            ),
        ]);
        let half_a_minute_later = at(17, 21, 48) + TimeDelta::milliseconds(30_001);
        assert_eq!(
            short_at("wake me in 20 minutes", false, half_a_minute_later),
            "22:09 Thu 17 Dec, Wake up"
        );
    }

    #[test]
    fn a_name_can_say_which_half_of_the_day() {
        all_mean(&[
            ("evening walk at 7", "19:00 next, Evening walk"),
            ("night shift at 10", "22:00 next, Night shift"),
            ("morning run at 6", "6:00 next, Morning run"),
            // The time says it already.
            ("evening walk at 5 pm", "17:00 next, Evening walk"),
        ]);
    }

    #[test]
    fn alarms_with_a_name() {
        all_mean(&[
            ("set an alarm for 7", "7:00 next"),
            ("set an alarm for 7 for yoga", "7:00 next, Yoga"),
            ("7 am alarm for yoga", "7:00 next, Yoga"),
            ("set a daily alarm at 7", "7:00 MTWTFSS"),
            ("yoga alarm every day at 7", "7:00 MTWTFSS, Yoga"),
            ("alarm 6:30 weekdays", "6:30 MTWTF--"),
            ("start dinner alarm at 5 pm", "17:00 next, Dinner"),
            ("remind me at 8 to call mum", "8:00 next, Call mum"),
            (
                "remind me to pay rent tomorrow at 9",
                "9:00 Fri 18 Dec, Pay rent",
            ),
            ("make tea at 4 pm", "16:00 next, Make tea"),
            ("set the table at 7 pm", "19:00 next, Set the table"),
            // A name that ends in "time" before the time, and one with a zone's word in it.
            ("tea time at 4 pm", "16:00 next, Tea time"),
            ("6 am mountain hike", "6:00 next, Mountain hike"),
        ]);
    }

    #[test]
    fn a_24_hour_clock_and_a_12_hour_clock() {
        each_means(&[
            ("wake me at 8", "8:00 next, Wake up", "8:00 next, Wake up"),
            ("at 12", "12:00 next", "12?"),
            ("wake me at 12", "12:00 next, Wake up", "12?"),
            ("lunch at 12 tomorrow", "12:00 Fri 18 Dec, Lunch", "12?"),
            ("wake me at quarter to 1", "0:45 next, Wake up", "12?"),
            ("today at 10", "10:00 Thu 17 Dec", "am/pm?"),
            ("on thursday at 10", "10:00 Thu 24 Dec", "am/pm?"),
            ("every day at 10", "10:00 MTWTFSS", "am/pm?"),
        ]);
        // "At 8" is 8:00 on a 24-hour clock. On a 12-hour clock it is asked, at any time of the
        // day, and the answer is taken as it is: 8 in the morning typed at 9 is tomorrow.
        let (seven, nine) = (at(17, 7, 0), at(17, 9, 0));
        assert_eq!(short_at("at 8", false, nine), "8:00 next");
        for now in [seven, nine] {
            assert_eq!(short_at("at 8", true, now), "am/pm?");
            assert_eq!(short_in("at 8", true, now, Some(Half::Pm)), "20:00 next");
        }
        assert_eq!(short_in("at 8", true, nine, Some(Half::Am)), "8:00 next");
        assert_eq!(
            short_in("today at 10", true, nine, Some(Half::Am)),
            "10:00 Thu 17 Dec"
        );
        assert_eq!(
            short_in("at 12:30", true, nine, Some(Half::Am)),
            "0:30 next"
        );
        assert_eq!(
            short_in("at 12:30", true, nine, Some(Half::Pm)),
            "12:30 next"
        );
        assert_eq!(
            short_in("wake me at 12", true, nine, Some(Half::Pm)),
            "12:00 next, Wake up"
        );
        // A half that was chosen changes nothing that was clear already.
        assert_eq!(
            short_in("at 7 pm", true, nine, Some(Half::Am)),
            "19:00 next"
        );
        assert_eq!(
            short_in("at 19:00", false, nine, Some(Half::Am)),
            "19:00 next"
        );
        assert_eq!(short_at("at 8", false, seven), "8:00 next");
        for h12 in [false, true] {
            assert_eq!(
                short_at("wake me at 8", h12, at(17, 9, 0)),
                "8:00 next, Wake up"
            );
        }
        // Being woken is in the morning, wherever "wake me" stands, at any time of the day.
        let mut wrong = Vec::new();
        for (said, wanted) in [
            ("wake me at 7", "7:00 next, Wake up"),
            ("Set an alarm to wake me up at 7", "7:00 next, Wake up"),
            ("set an alarm to wake me at 7", "7:00 next, Wake up"),
            ("I need to wake up at 6:30", "6:30 next, Wake up"),
            ("remind me to wake up at 6:30", "6:30 next, Wake up"),
            ("at 7 wake me up", "7:00 next, Wake up"),
            (
                "set an alarm to wake me up at 7 tomorrow",
                "7:00 Fri 18 Dec, Wake up",
            ),
        ] {
            for (hour, minute) in [(7, 1), (10, 0), (13, 0), (18, 59)] {
                let got = short_at(said, true, at(17, hour, minute));
                if got != wanted {
                    let w = format!("{said:?} at {hour}:{minute:02}: got {got:?}, want {wanted:?}");
                    wrong.push(w);
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// When summer time ends in Berlin the clock shows 2:00 to 2:59 twice, on 25 October 2026.
    #[test]
    fn wake_me_in_a_while_across_the_hour_that_comes_twice() {
        use chrono_tz::Europe::Berlin;
        let rings = |hour: u32, minute: u32| {
            let now = Berlin
                .with_ymd_and_hms(2026, 10, 24, hour, minute, 0)
                .unwrap();
            let now = now.to_utc();
            let Ok(Asked::Alarm(a)) = understand("wake me in 8 hours", false, now, &Berlin) else {
                panic!("an alarm");
            };
            let date = a.date.expect("a date");
            let at = instant(date, a.hour, a.minute, &Berlin).expect("a time");
            assert!(at >= now + TimeDelta::hours(8), "never too early");
            (
                date.format("%-d %b").to_string(),
                a.hour,
                a.minute,
                (at - now).num_minutes(),
            )
        };
        // In the first of the two.
        assert_eq!(rings(18, 30), ("25 Oct".to_owned(), 2, 30, 8 * 60));
        // In the second: 2:30 again would be an hour early, so it is the first minute after it.
        assert_eq!(rings(19, 30), ("25 Oct".to_owned(), 3, 0, 8 * 60 + 30));
        assert_eq!(rings(20, 30), ("25 Oct".to_owned(), 3, 30, 8 * 60));
    }

    #[test]
    fn what_isnt_clear_is_never_guessed() {
        let long = "a".repeat(MAX_SENTENCE - 10) + " at 8 today";
        assert_eq!(long.chars().count(), MAX_SENTENCE + 1);
        let refused = [
            // Nothing, or not enough.
            "",
            "   ",
            "8",
            "alarm",
            "timer",
            "timer 10",
            "every day",
            "yoga",
            "tomorrow",
            "remind me to call mum",
            long.as_str(),
            // No such time.
            "7:75",
            "25:00",
            "wake me at 25",
            "at 7:5",
            "13 pm",
            "0 pm",
            "8 pm in the morning",
            "31 november at 8",
            "0 minutes to 8",
            "0 minutes",
            "wake me in 0 minutes",
            // Two of something.
            "8 or 9",
            "at 8 and at 9",
            "at 8 or 9",
            "10-15 minutes",
            "10 to 15 minutes",
            "rice 10 or 15 minutes",
            "10 minutes for rice and 5 for eggs",
            "10 minutes at 7",
            "yoga 7 to 8 pm",
            "yoga 7-8 pm",
            "8:30-9:30 meeting",
            "set an alarm and a timer for 10 minutes",
            "wake me at 7 and tell me the news",
            // The other way round.
            "don't wake me at 8",
            "do not wake me at 8",
            "no alarm at 7",
            "cancel my 7:00 alarm",
            "turn off alarm at 7",
            "turn off the alarm at 7",
            "remove yoga alarm at 7",
            "stop at 7",
            "skip yoga tomorrow at 7",
            "move yoga to 8 pm",
            "only weekdays at 7",
            "weekdays except friday at 7",
            "every day but sunday at 7",
            // A question.
            "is there an alarm at 7",
            "is there an alarm at 7?",
            "what rings at 7",
            "8 pm?",
            // A change to an alarm that is there.
            "make it 8 am",
            "set it 8 am",
            // A change to a timer that runs.
            "10 more minutes",
            "10 minutes more",
            "add 10 minutes",
            "snooze 10 minutes",
            // Days that aren't every week, or not this one.
            "every other monday at 7",
            "every second monday at 7",
            "every 10 minutes",
            "first monday at 7",
            "next friday at 7",
            "last friday at 7",
            "monday next week at 7",
            "yesterday at 7",
            "this monday and thursday at 7",
            "monday mornings at 8",
            "weekly review friday at 4 pm",
            "in january at 8",
            "on christmas at 8",
            "on the 24th at 8",
            "alternate mondays at 7",
            "alternating mondays at 7",
            "biweekly monday at 7",
            "bi-weekly monday at 7",
            "fortnightly on monday at 7",
            "hourly chime at 9",
            "weekdays at 7 excluding holidays",
            "starting monday at 7",
            // Another place's time.
            "8 am london time",
            "at 7 UTC",
            "8 am pacific",
            "8 am Pacific standard",
            "9 am GMT+1",
            "at 9 utc-5",
            // Woken by a timer.
            "set a timer to wake me in 20 minutes",
            // Around it, not at it.
            "around 7 pm",
            "before 7 pm",
            "after 7 pm",
            "until 7 pm",
            "at 7ish",
            // A number that may be something else.
            "dinner for 8",
            "dinner for 8 tomorrow",
            "table 8 tomorrow",
            "wake me at 10 minutes",
            "1:30 hours",
            "1.30 hours",
            "1 hour 30 push-ups",
            // A night belongs to two days.
            "midnight tomorrow",
            "friday at midnight",
            // A day that was mistyped isn't a name.
            "wendesday at 8 am",
            "yoga satuday at 8 am",
            // A timer has no time of the day.
            "timer at 7",
        ];
        let mut wrong = Vec::new();
        for said in refused {
            for h12 in [false, true] {
                let got = short(said, h12);
                if got != "?" {
                    wrong.push(format!("{said:?} (12 hours: {h12}) became {got:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_refusal_says_what_to_try() {
        assert_eq!(
            NotClear::Unknown.words(),
            "I didn't get that. Try “Wake me at 8 tomorrow” or “10 minutes for rice”."
        );
        assert_eq!(
            NotClear::NoonOrMidnight.words(),
            "Is that noon or midnight? Say one of the two."
        );
        for said in ["Wake me at 8 tomorrow", "10 minutes for rice"] {
            assert_ne!(short(said, true), "?", "the example itself is understood");
        }
    }

    /// Words of every kind in every order: what comes out can be set, and nothing panics.
    #[test]
    fn any_words_in_any_order() {
        const ANY: &str = "\
            wake me|remind me|set|alarm|timer|at|in|for|to|on|the|a|and|or|-|,|every|this|\
            friday|weekends|tomorrow|tonight|24|december|8|07:30|7.30|half|quarter|past|pm|am|\
            minutes|hour|noon|midnight|morning|yoga|?|é\u{301}";
        let now = at(17, 21, 48);
        let any = || ANY.split('|');
        let beginning_with = move |a: &str| {
            let mut understood = 0;
            for b in any() {
                for c in any() {
                    let said = format!("{a} {b} {c}");
                    match understand(&said, true, now, &Kolkata) {
                        Ok(Asked::Alarm(x)) => {
                            assert!(x.hour < 24 && x.minute < 60, "{said}");
                            assert!(x.days.is_valid(), "{said}");
                            assert!(x.date.is_none() || x.days.is_once(), "{said}");
                            understood += 1;
                        }
                        Ok(Asked::Timer { seconds, .. }) => {
                            assert!(seconds > 0, "{said}");
                            understood += 1;
                        }
                        Err(_) => {}
                    }
                }
            }
            understood
        };
        // More than 50,000 sentences, so on all processors.
        let understood: u32 = std::thread::scope(|s| {
            let all: Vec<_> = any().map(|a| s.spawn(move || beginning_with(a))).collect();
            all.into_iter().map(|t| t.join().unwrap()).sum()
        });
        assert!(understood > 100, "only {understood} were understood");
    }
}
