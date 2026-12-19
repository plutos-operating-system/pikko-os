//! Which sentences are for Clock at all.
//!
//! The home screen takes every kind of request, so this is strict: what isn't clearly about an
//! alarm or a timer goes where it went before there was a Clock. What a sentence that sets one
//! means isn't decided here. The ringer does that, and has the last word.

use std::sync::OnceLock;

use regex::{Captures, Regex};

use crate::ipc::ClockKind;

/// As much as the ringer takes, in characters.
const MAX_SENTENCE: usize = 200;

/// What a person wants from Clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// A new alarm or timer. The sentence itself goes to the ringer.
    Set,
    /// "Stop": what rings, and nothing else.
    Stop,
    /// "Stop it": what rings, or else what was just set.
    StopIt,
    /// "Cancel it": what was just set, or else what rings.
    CancelIt,
    /// "Stop the alarm", "cancel the timer". `off`: also an alarm that only waits for its time.
    End { what: ClockKind, off: bool },
    /// "Cancel the 7:00 alarm", "stop the rice timer". `off` as for `End`.
    Named {
        what: ClockKind,
        which: String,
        off: bool,
    },
    /// `usual`: for ten minutes, the only length there is.
    Snooze { usual: bool },
    /// Both kinds when none is named.
    List(Option<ClockKind>),
}

/// What `said` asks Clock for, or `None` when it is for somebody else.
pub fn asked(said: &str) -> Option<Asked> {
    let said = plain(said)?;
    let said = direct(&said);
    whole_sentence(said).or_else(|| sets_one(said).then_some(Asked::Set))
}

/// The words in lower case, with one space between them and without commas and the like. `None` for
/// more than one line, or more than the ringer takes.
fn plain(said: &str) -> Option<String> {
    let said = said.trim();
    if said.contains('\n') || said.chars().count() > MAX_SENTENCE {
        return None;
    }
    let low = said.to_lowercase().replace('’', "'");
    let words: Vec<&str> = low
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    Some(words.join(" "))
}

/// Without "please" and the like. The ringer leaves out the same words.
fn direct(mut said: &str) -> &str {
    const BEFORE: [&str; 8] = [
        "please ",
        "ok ",
        "okay ",
        "hey ",
        "can you ",
        "could you ",
        "would you ",
        "will you ",
    ];
    const AFTER: [&str; 3] = [" please", " thanks", " thank you"];
    loop {
        let before = BEFORE.iter().find_map(|w| said.strip_prefix(w));
        match before.or_else(|| AFTER.iter().find_map(|w| said.strip_suffix(w))) {
            Some(rest) => said = rest,
            None => return said,
        }
    }
}

// ----------------------------------------------------------- whole sentences

struct Patterns {
    stop: Regex,
    stop_it: Regex,
    cancel_it: Regex,
    stop_one: Regex,
    stop_snooze: Regex,
    turn_off_one: Regex,
    named: Regex,
    named_behind: Regex,
    snooze: Regex,
    snooze_other: Regex,
    list: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let r = |s: &str| Regex::new(&format!("^(?:{s})$")).unwrap();
        // "the alarm", "all my timers"
        let one = r"(?:(?:the|my|that|this|all|all the|all my) )?(alarm|timer)s?";
        // "alarms", "timers and alarms"
        let list = r"(alarm|timer)s?(?: and (?:my )?(alarm|timer)s?)?";
        Patterns {
            stop: r(
                r"stop(?: ringing| beeping| (?:the|that|this) (?:ringing|beeping|noise))?|be quiet|quiet|(?:i'm|i am) (?:up|awake)",
            ),
            stop_it: r(
                r"(?:stop|silence) (?:it|that|this)|(?:turn|switch) (?:it|that|this) off|(?:turn|switch) off (?:it|that|this)",
            ),
            cancel_it: r(r"cancel|(?:cancel|delete|remove) (?:it|that|this)(?: one)?"),
            stop_one: r(&format!("(?:stop|end|silence|dismiss) {one}")),
            stop_snooze: r(r"(?:stop|end|cancel) (?:the |my )?snooze|stop snoozing"),
            turn_off_one: r(&format!(
                "(?:cancel|turn off|switch off) {one}|(?:turn|switch) {one} off"
            )),
            named: r(
                r"(?P<verb>stop|end|cancel|turn off|switch off) (?:the|my) (?P<which>.+) (alarm|timer)",
            ),
            named_behind: r(
                r"(?P<verb>stop|end|cancel|turn off|switch off) (?:the|my) (alarm|timer) (?:at|for|called|named) (?P<which>.+)",
            ),
            snooze: r(
                r"snooze(?: (?:it|that|this|the alarm|my alarm))?(?:(?: for)? (?:10|ten)(?: more)? (?:minute|min)s?)?",
            ),
            snooze_other: r(
                r"snooze(?: (?:it|that|this|the alarm|my alarm))?(?: for)? (?:half an|[a-z0-9-]+)(?: more)? (?:minute|min|hour)s?",
            ),
            list: r(&[
                format!(
                    "(?:what|which) {list} (?:do i have|have i (?:set|got)|(?:is|are) (?:on|set|running|there))(?: (?:on|set|running|now|right now))?"
                ),
                format!("(?:show|list)(?: me)?(?: all)?(?: my| the)? {list}"),
                format!("(?:all )?my {list}"),
                format!(
                    "(?:do i have|have i got|is there|are there) (?:an?|any) {list}(?: (?:on|set|running|now|right now))?"
                ),
                "(?:when is|when's|what is|what's) (?:my|the) next (alarm)".to_owned(),
                "how (?:long|much time) (?:is )?left on (?:the|my) (timer)s?".to_owned(),
            ]
            .join("|")),
        }
    })
}

/// The kinds that were named, in their order.
fn kinds(c: &Captures<'_>) -> Vec<ClockKind> {
    c.iter()
        .skip(1)
        .flatten()
        .filter_map(|m| match m.as_str() {
            "alarm" => Some(ClockKind::Alarm),
            "timer" => Some(ClockKind::Timer),
            _ => None,
        })
        .collect()
}

fn whole_sentence(said: &str) -> Option<Asked> {
    let p = patterns();
    for (pattern, asked) in [
        (&p.stop, Asked::Stop),
        (&p.stop_it, Asked::StopIt),
        (&p.cancel_it, Asked::CancelIt),
        (
            &p.stop_snooze,
            Asked::End {
                what: ClockKind::Alarm,
                off: false,
            },
        ),
        (&p.snooze, Asked::Snooze { usual: true }),
        (&p.snooze_other, Asked::Snooze { usual: false }),
    ] {
        if pattern.is_match(said) {
            return Some(asked);
        }
    }
    for (pattern, off) in [(&p.stop_one, false), (&p.turn_off_one, true)] {
        if let Some(c) = pattern.captures(said) {
            return Some(Asked::End {
                what: *kinds(&c).first()?,
                off,
            });
        }
    }
    if let Some(c) = p.list.captures(said) {
        return Some(Asked::List(match kinds(&c).as_slice() {
            [one] => Some(*one),
            [one, other] if one == other => Some(*one),
            _ => None,
        }));
    }
    let c = p
        .named_behind
        .captures(said)
        .or_else(|| p.named.captures(said))?;
    Some(Asked::Named {
        what: *kinds(&c).first()?,
        which: c["which"].to_owned(),
        off: !matches!(&c["verb"], "stop" | "end"),
    })
}

// ------------------------------------------------------------ setting one

/// Words that say when or how long.
const TIME: &str = "\
    zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen \
    sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety \
    half quarter hour hours hr hrs h minute minutes min mins m second seconds sec secs s \
    noon midday midnight am pm a.m p.m o'clock oclock past today tonight tomorrow morning \
    afternoon evening night every each daily everyday day weekday weekdays weekend weekends \
    monday tuesday wednesday thursday friday saturday sunday mon tue tues wed weds thu thur thurs \
    fri sat sun mondays tuesdays wednesdays thursdays fridays saturdays sundays \
    january february march april may june july august september october november december \
    jan feb mar apr jun jul aug sep sept oct nov dec";
/// With one of these it is for every day or every week.
const REPEATS: &str = "every each daily everyday weekdays weekends mondays tuesdays wednesdays \
    thursdays fridays saturdays sundays";
/// A sentence with one of these tells something, it doesn't ask for anything.
const TELLS: &str = "is are was were did does has had went goes rang rings";

fn among(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

/// "7:30", "ten-minute", "tomorrow".
fn is_time(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit()) || word.split('-').all(|w| among(w, TIME))
}

fn is_article(word: &str) -> bool {
    matches!(word, "a" | "an" | "the")
}

/// Whether `said` asks for a new alarm or timer. It may still be one that the ringer doesn't
/// understand.
fn sets_one(said: &str) -> bool {
    let behind = |beginning: &str| said.strip_prefix(beginning)?.strip_prefix(' ');
    // Nobody says that to a computer about anything else.
    if ["wake me", "wake us", "wake up", "get me up"]
        .iter()
        .any(|b| behind(b).is_some_and(|rest| rest != "up"))
    {
        return true;
    }
    if let Some(rest) = behind("remind me").or_else(|| behind("remind us")) {
        // "Remind me what I said about yoga" is a question. What comes every day may be a job.
        let first = rest.split(' ').next().unwrap_or_default();
        return (matches!(first, "to" | "in" | "at" | "on" | "about") || is_time(first))
            && !rest.split(' ').any(|w| among(w, REPEATS));
    }

    let words: Vec<&str> = said.split(' ').collect();
    let Some(thing) = words.iter().position(|w| matches!(*w, "alarm" | "timer")) else {
        return false;
    };
    let after = &words[thing + 1..];
    let verb = words[0];
    let start = match verb {
        "set" | "start" | "add" | "make" | "create" => 1,
        _ if ["give me", "i need", "i want", "i'd like"]
            .iter()
            .any(|b| behind(b).is_some()) =>
        {
            2
        }
        _ => 0,
    };
    let Some(before) = words.get(start..thing) else {
        return false;
    };
    let new = |w: &str| is_article(w) || matches!(w, "my" | "new" | "another" | "one");
    // "Set a meeting timer", "add 10 minutes to the timer".
    if !before.iter().all(|w| new(w) || is_time(w)) {
        return false;
    }
    let timed = before.iter().any(|w| is_time(w));
    match (verb, after) {
        // "10 minute timer", "alarm at 7". But "the alarm at 7" and "my alarm" are there already.
        _ if start == 0 => {
            !before.iter().any(|w| matches!(*w, "the" | "my"))
                && (timed || after.iter().any(|w| is_time(w)))
                && only_names_one(after)
        }
        // A timer can also be something to build.
        ("make" | "create", []) => timed,
        ("make" | "create", ["for" | "called" | "named", _, ..]) if timed => true,
        ("make" | "create", ["for", next, ..]) => is_time(next) || is_article(next),
        (_, []) => true,
        ("set" | "start" | "give" | "i" | "i'd", ["to", _, ..]) => true,
        (_, ["to", ..]) => false,
        (_, ["for" | "called" | "named", _, ..]) => true,
        // "A timer in 10 minutes", but not "a timer in Python".
        (_, ["at" | "in" | "of" | "on", next, ..]) => is_time(next) || is_article(next),
        (_, [next, ..]) => is_time(next),
    }
}

/// Behind "alarm" or "timer": time words, and perhaps what it is for. "Alarm at 7 didn't ring"
/// says more than that.
fn only_names_one(after: &[&str]) -> bool {
    let small = |w: &str| is_article(w) || matches!(w, "at" | "in" | "on" | "for" | "of" | "and");
    let n = after.iter().take_while(|w| small(w) || is_time(w)).count();
    let (times, name) = after.split_at(n);
    let Some(first) = name.first() else {
        return true;
    };
    let led = matches!(*first, "called" | "named")
        || times.iter().rev().find(|w| !is_article(w)) == Some(&"for");
    led && !name.iter().any(|w| w.ends_with("n't") || among(w, TELLS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Named {
        said: String,
        what: ClockKind,
        which: String,
        off: bool,
    }

    /// The same list that the ringer's and the home screen's tests read.
    #[derive(Deserialize)]
    struct Sentences {
        set: Vec<String>,
        set_unclear: Vec<String>,
        stop: Vec<String>,
        stop_it: Vec<String>,
        cancel_it: Vec<String>,
        stop_alarm: Vec<String>,
        turn_off_alarm: Vec<String>,
        stop_timer: Vec<String>,
        turn_off_timer: Vec<String>,
        named: Vec<Named>,
        snooze: Vec<String>,
        snooze_other: Vec<String>,
        list_alarms: Vec<String>,
        list_timers: Vec<String>,
        list_all: Vec<String>,
        not_for_clock: Vec<String>,
    }

    #[test]
    fn every_sentence_goes_where_it_belongs() {
        let all: Sentences =
            serde_json::from_str(include_str!("../../tests/data/clock_sentences.json"))
                .expect("the list");
        let end = |what, off| Some(Asked::End { what, off });
        let (alarm, timer) = (ClockKind::Alarm, ClockKind::Timer);
        let mut table: Vec<(&String, Option<Asked>)> = Vec::new();
        for (sentences, wanted) in [
            (&all.set, Some(Asked::Set)),
            (&all.set_unclear, Some(Asked::Set)),
            (&all.stop, Some(Asked::Stop)),
            (&all.stop_it, Some(Asked::StopIt)),
            (&all.cancel_it, Some(Asked::CancelIt)),
            (&all.stop_alarm, end(alarm, false)),
            (&all.turn_off_alarm, end(alarm, true)),
            (&all.stop_timer, end(timer, false)),
            (&all.turn_off_timer, end(timer, true)),
            (&all.snooze, Some(Asked::Snooze { usual: true })),
            (&all.snooze_other, Some(Asked::Snooze { usual: false })),
            (&all.list_alarms, Some(Asked::List(Some(alarm)))),
            (&all.list_timers, Some(Asked::List(Some(timer)))),
            (&all.list_all, Some(Asked::List(None))),
            (&all.not_for_clock, None),
        ] {
            assert!(!sentences.is_empty());
            table.extend(sentences.iter().map(|s| (s, wanted.clone())));
        }
        table.extend(all.named.iter().map(|n| {
            let (what, which, off) = (n.what, n.which.clone(), n.off);
            (&n.said, Some(Asked::Named { what, which, off }))
        }));
        let wrong: Vec<String> = table
            .iter()
            .filter(|(said, wanted)| asked(said) != *wanted)
            .map(|(said, wanted)| format!("{said:?}: got {:?}, want {wanted:?}", asked(said)))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_long_or_empty_one_is_not_for_clock() {
        let long = format!("wake me at 7 for {}", "yoga ".repeat(40));
        for said in ["", " ", "?", "…", &long] {
            assert_eq!(asked(said), None, "{said:?}");
        }
        let fits = format!("wake me at 7 for {}", "y".repeat(200 - 17));
        assert_eq!(asked(&fits), Some(Asked::Set));
    }
}
