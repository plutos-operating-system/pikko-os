//! The cities of the world clock, and finding one by what a person types.
//!
//! `data/cities.tsv` comes from GeoNames (CC BY 4.0, see `data/NOTICE`) and is made by
//! `tools/build_cities.py`: every city with 100,000 people or more and every capital, the biggest
//! first. It is part of the program, so nothing is looked up on the internet. The rules of the
//! time zones aren't in it: those are the system's.

/// What is found at most.
pub const MAX_FOUND: usize = 6;
/// In characters; a longer text is no city.
const MAX_TYPED: usize = 60;

static LIST: &str = include_str!("../../data/cities.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct City {
    /// Its number in GeoNames, which stays when the list is made anew.
    pub id: u32,
    pub name: &'static str,
    pub country: &'static str,
    /// "Asia/Kolkata".
    pub zone: &'static str,
}

/// A line of the list: the city, and what it is called in small plain letters, its own name first.
fn read(line: &'static str) -> Option<(City, &'static str)> {
    let mut parts = line.split('\t');
    let mut part = || parts.next();
    let city = City {
        id: part()?.parse().ok()?,
        name: part()?,
        country: part()?,
        zone: part()?,
    };
    Some((city, part()?))
}

fn all(list: &'static str) -> impl Iterator<Item = (City, &'static str)> {
    list.lines().filter_map(read)
}

pub fn city(id: u32) -> Option<City> {
    all(LIST).map(|(city, _)| city).find(|c| c.id == id)
}

/// The cities that `typed` may be the beginning of, the likeliest first: by the name they have,
/// then by a later word of it, then by what they are or were called elsewhere ("Bombay"). Bigger
/// ones come first.
pub fn find(typed: &str) -> Vec<City> {
    find_in(LIST, typed)
}

fn find_in(list: &'static str, typed: &str) -> Vec<City> {
    let typed = fold(typed);
    if typed.is_empty() || typed.chars().count() > MAX_TYPED {
        return Vec::new();
    }
    let mut found: [Vec<City>; 3] = Default::default();
    for (city, names) in all(list) {
        let (own, others) = names.split_once(',').unwrap_or((names, ""));
        let place = if own.starts_with(&typed) {
            0
        } else if begins_a_word(own, &typed) {
            1
        } else if others.split(',').any(|name| name.starts_with(&typed)) {
            2
        } else {
            continue;
        };
        if found[place].len() < MAX_FOUND {
            found[place].push(city);
        }
    }
    let mut found = found.concat();
    found.truncate(MAX_FOUND);
    found
}

/// "york" in "new york".
fn begins_a_word(name: &str, typed: &str) -> bool {
    name.match_indices(' ')
        .any(|(i, _)| name[i + 1..].starts_with(typed))
}

/// Small plain letters, as in the list: without accents, a space for a sign between two words, and
/// nothing for an apostrophe or a full stop. Letters of other scripts stay.
fn fold(text: &str) -> String {
    let mut plain = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'a'..='z' => plain.push(c),
            '\'' | '’' | '‘' | '`' | '´' | '.' | '\u{2b0}'..='\u{36f}' => {}
            _ => match PLAIN.iter().find(|(_, marked)| marked.contains(c)) {
                Some((letter, _)) => plain.push_str(letter),
                None if c.is_alphabetic() => plain.push(c),
                None => plain.push(' '),
            },
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every Latin letter with a mark, and the plain one it is typed as.
const PLAIN: [(&str, &str); 30] = [
    ("a", "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặə"),
    ("ae", "æǣǽ"),
    ("b", "ḃḅḇ"),
    ("c", "çćĉċčḉ"),
    ("d", "ðďđḋḍḏḑḓ"),
    ("e", "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"),
    ("f", "ḟ"),
    ("g", "ĝğġģǧǵḡ"),
    ("h", "ĥħȟḣḥḧḩḫẖ"),
    ("i", "ìíîïĩīĭįıǐȉȋḭḯỉị"),
    ("j", "ĵǰ"),
    ("k", "ķǩḱḳḵ"),
    ("l", "ĺļľłḷḹḻḽ"),
    ("m", "ḿṁṃ"),
    ("n", "ñńņňǹṅṇṉṋ"),
    ("ng", "ŋ"),
    ("o", "òóôõöøōŏőơǒǫǭǿȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ"),
    ("oe", "œ"),
    ("p", "ṕṗ"),
    ("r", "ŕŗřȑȓṙṛṝṟ"),
    ("s", "śŝşšșṡṣṥṧṩ"),
    ("ss", "ß"),
    ("t", "ţťŧțṫṭṯṱẗ"),
    ("th", "þ"),
    ("u", "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"),
    ("v", "ṽṿ"),
    ("w", "ŵẁẃẅẇẉẘ"),
    ("x", "ẋẍ"),
    ("y", "ýÿŷȳẏẙỳỵỷỹ"),
    ("z", "źżžẑẓẕ"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Twelve lines as they stand in the list.
    const FEW: &str = "\
1275339\tMumbai\tIndia\tAsia/Kolkata\tmumbai,bom,bombaj,bombay
3448439\tSão Paulo\tBrazil\tAmerica/Sao_Paulo\tsao paulo,san pablo,sanpaulu
2643743\tLondon\tUnited Kingdom\tEurope/London\tlondon,lon,londra,londres
5128581\tNew York\tUnited States\tAmerica/New_York\tnew york,new york city,nova york,nyc
1277333\tBengaluru\tIndia\tAsia/Kolkata\tbengaluru,bangalore,blr
1796236\tShanghai\tChina\tAsia/Shanghai\tshanghai,sanghaj
3936456\tLima\tPeru\tAmerica/Lima\tlima
6058560\tLondon\tCanada\tAmerica/Toronto\tlondon,londres
1790630\tXi'an\tChina\tAsia/Shanghai\txian,sian
3333169\tYork\tUnited Kingdom\tEurope/London\tyork,eboracum
217695\tBoma\tDemocratic Republic of the Congo\tAfrica/Kinshasa\tboma
3413829\tReykjavík\tIceland\tAtlantic/Reykjavik\treykjavik,rejkjavik
";

    fn found(typed: &str) -> Vec<String> {
        find_in(FEW, typed)
            .iter()
            .map(|c| format!("{}, {}", c.name, c.country))
            .collect()
    }

    #[test]
    fn a_city_is_found_by_what_it_is_or_was_called() {
        for (typed, wanted) in [
            ("mumbai", "Mumbai, India"),
            ("Bombay", "Mumbai, India"),
            ("bangalore", "Bengaluru, India"),
            ("sao paulo", "São Paulo, Brazil"),
            ("São Paulo", "São Paulo, Brazil"),
            // Typed on a keyboard that sends the accent by itself.
            ("Sa\u{303}o Paulo", "São Paulo, Brazil"),
            ("SÃO-PAULO ", "São Paulo, Brazil"),
            ("xi’an", "Xi'an, China"),
            ("xian", "Xi'an, China"),
            ("REYKJAVÍK", "Reykjavík, Iceland"),
            ("nyc", "New York, United States"),
        ] {
            assert_eq!(
                found(typed).first().map(String::as_str),
                Some(wanted),
                "{typed}"
            );
        }
    }

    #[test]
    fn its_own_name_comes_first_then_the_bigger_one() {
        assert_eq!(
            found("london"),
            ["London, United Kingdom", "London, Canada"]
        );
        // Boma is small, but it is called that.
        assert_eq!(
            found("bom"),
            ["Boma, Democratic Republic of the Congo", "Mumbai, India"]
        );
        assert_eq!(
            found("york"),
            ["York, United Kingdom", "New York, United States"]
        );
        assert_eq!(found("san"), ["São Paulo, Brazil", "Shanghai, China"]);
        assert_eq!(found("ork"), [""; 0], "not in the middle of a word");
        assert_eq!(found("l").len(), 3);
    }

    #[test]
    fn nothing_is_found_by_nothing() {
        for typed in ["", "  ", "-", "'", "xyz", "12", &"a".repeat(61), "london,"] {
            let n = if typed == "london," { 2 } else { 0 };
            assert_eq!(found(typed).len(), n, "{typed:?}");
        }
    }

    #[test]
    fn six_at_most() {
        assert_eq!(find("a").len(), MAX_FOUND);
    }

    #[test]
    fn the_real_list() {
        assert!(LIST.len() < 1024 * 1024, "{} bytes", LIST.len());
        let lines: Vec<(City, &str)> = all(LIST).collect();
        assert_eq!(lines.len(), LIST.lines().count(), "every line is a city");
        assert!(lines.len() > 5000, "{}", lines.len());
        let ids: HashSet<u32> = lines.iter().map(|(c, _)| c.id).collect();
        assert_eq!(ids.len(), lines.len(), "no number twice");
        let shown: HashSet<_> = lines.iter().map(|(c, _)| (c.name, c.country)).collect();
        assert_eq!(shown.len(), lines.len(), "two that look the same");
        for (c, names) in &lines {
            assert!(!c.name.is_empty() && !c.country.is_empty(), "{c:?}");
            assert!(c.zone.parse::<chrono_tz::Tz>().is_ok(), "{c:?}");
            // Both programs fold in the same way, so a name finds its city.
            assert_eq!(names.split(',').next(), Some(fold(c.name).as_str()));
            assert!(
                names
                    .split(',')
                    .all(|n| !n.is_empty() && fold(n) == n && n.chars().count() <= MAX_TYPED),
                "{names}"
            );
        }
        let (biggest, _) = lines[0];
        assert_eq!(city(biggest.id), Some(biggest));
        assert_eq!(city(0), None);
    }

    #[test]
    fn the_cities_of_the_design() {
        for (typed, name, country, zone) in [
            ("london", "London", "United Kingdom", "Europe/London"),
            ("new york", "New York", "United States", "America/New_York"),
            ("sydney", "Sydney", "Australia", "Australia/Sydney"),
            ("bombay", "Mumbai", "India", "Asia/Kolkata"),
            ("bangalore", "Bengaluru", "India", "Asia/Kolkata"),
        ] {
            let c = find(typed)[0];
            assert_eq!((c.name, c.country, c.zone), (name, country, zone));
        }
    }

    #[test]
    fn a_region_tells_two_of_a_name_apart() {
        let found = find("aurora");
        let mut zones: Vec<_> = found.iter().map(|c| (c.country, c.zone)).collect();
        zones.sort_unstable();
        assert_eq!(
            zones,
            [
                ("Colorado, United States", "America/Denver"),
                ("Illinois, United States", "America/Chicago"),
            ]
        );
        // And no quarters of a city.
        let paris = find("paris");
        assert_eq!((paris[0].name, paris[0].country), ("Paris", "France"));
        assert!(
            paris.iter().all(|c| !c.name.contains(char::is_numeric)),
            "{paris:?}"
        );
    }
}
