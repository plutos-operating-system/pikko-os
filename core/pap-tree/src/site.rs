//! Sites (Task 44a): a web page's rights go by its site, the exact origin
//! the browser itself reports for the page, never what the page says.
//!
//! - A site is an exact origin: `https://mail.example.com` is not
//!   `https://example.com`, and a port other than the usual one is part of
//!   it (`https://example.com:8443`).
//! - Only `https`, and `http` or `https` on `localhost` for developers.
//!   Never `data:`, `blob:`, files, the browser's own pages or a page with
//!   no origin: those have no site, and a page with no site is never read.
//! - The host is always ASCII: a host with letters outside ASCII (often a
//!   look-alike, "аpple.com" with a Cyrillic "а") is shown as the browser
//!   sends it on the network, `xn--pple-43d.com`, so it never looks like
//!   another.
//! - The full address (path, query, fragment, sign-in) is never kept.
//!
//! Browsers are told apart from other apps by their app id ([`is_browser`]):
//! only a browser's documents are sites. Apps built on a web view (Plutos's
//! own, Electron apps) are apps, not sites.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A site: `https://<ascii host>[:<port>]`, or the same with `http` for
/// `localhost`. Made only by [`Site::from_url`] or [`Site::parse`], so it is
/// always in that one form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Site(String);

/// The longest host kept (DNS's limit).
const MAX_HOST: usize = 253;
/// The longest label of a host.
const MAX_LABEL: usize = 63;

impl Site {
    /// The site of `url`, an address as a browser reports it: None unless
    /// it is `https` (or `http`/`https` on `localhost`) with a host.
    pub fn from_url(url: &str) -> Option<Site> {
        // RED: switched off until the next commit.
        if !url.is_empty() {
            return None;
        }
        let (scheme, rest) = url.split_once(':')?;
        if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "https" && scheme != "http" {
            return None;
        }
        let rest = rest.strip_prefix("//")?;
        let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
        let authority = &rest[..end];
        if authority
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        // A sign-in in the address is not part of the site.
        let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        // An IPv6 address: not read (fail closed).
        if host_port.starts_with('[') {
            return None;
        }
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (host_port, None),
        };
        let port = match port {
            None | Some("") => None,
            Some(p) => {
                if p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: u32 = p.parse().ok()?;
                if n == 0 || n > u32::from(u16::MAX) {
                    return None;
                }
                Some(n)
            }
        };
        let host = ascii_host(host)?;
        let local = host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1";
        if scheme == "http" && !local {
            return None;
        }
        let usual = if scheme == "https" { 443 } else { 80 };
        Some(Site(match port.filter(|p| *p != usual) {
            Some(p) => format!("{scheme}://{host}:{p}"),
            None => format!("{scheme}://{host}"),
        }))
    }

    /// A site already written in its one form (a saved file, a message):
    /// None for anything else.
    pub fn parse(s: &str) -> Option<Site> {
        Site::from_url(s).filter(|site| site.0 == s)
    }

    /// The site as written: `https://mail.example.com`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The site as people read it: the host, and its port if it has one
    /// (`mail.example.com`, `localhost:8080`).
    pub fn host(&self) -> &str {
        self.0.split_once("://").map_or(&self.0, |(_, h)| h)
    }
}

impl std::fmt::Display for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `host` in lower case and ASCII, every label checked; a label with
/// letters outside ASCII is written as the network writes it (`xn--`).
fn ascii_host(host: &str) -> Option<String> {
    if host.is_empty() || host.contains('%') {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for label in host.split('.') {
        if label.is_empty() {
            return None;
        }
        let label: String = label.nfc().flat_map(char::to_lowercase).nfc().collect();
        let ascii = if label.is_ascii() {
            label
        } else {
            if !label
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || is_combining_mark(c))
            {
                return None;
            }
            let chars: Vec<char> = label.chars().collect();
            format!("xn--{}", punycode(&chars)?)
        };
        let fine = ascii.len() <= MAX_LABEL
            && ascii
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !fine {
            return None;
        }
        out.push(ascii);
    }
    let host = out.join(".");
    (host.len() <= MAX_HOST).then_some(host)
}

/// RFC 3492's encoding of one label (without the `xn--`).
fn punycode(input: &[char]) -> Option<String> {
    const BASE: u32 = 36;
    const TMIN: u32 = 1;
    const TMAX: u32 = 26;
    const INITIAL_N: u32 = 128;
    const INITIAL_BIAS: u32 = 72;
    fn digit(d: u32) -> char {
        let d = d as u8;
        if d < 26 {
            char::from(b'a' + d)
        } else {
            char::from(b'0' + d - 26)
        }
    }
    fn adapt(delta: u32, points: u32, first: bool) -> u32 {
        const SKEW: u32 = 38;
        const DAMP: u32 = 700;
        let mut delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / points;
        let mut k = 0;
        while delta > ((BASE - TMIN) * TMAX) / 2 {
            delta /= BASE - TMIN;
            k += BASE;
        }
        k + (BASE - TMIN + 1) * delta / (delta + SKEW)
    }
    let mut out: String = input.iter().filter(|c| c.is_ascii()).collect();
    let basic = u32::try_from(out.len()).ok()?;
    let total = u32::try_from(input.len()).ok()?;
    if basic > 0 {
        out.push('-');
    }
    let (mut n, mut delta, mut bias, mut h) = (INITIAL_N, 0u32, INITIAL_BIAS, basic);
    while h < total {
        let m = input
            .iter()
            .map(|c| u32::from(*c))
            .filter(|c| *c >= n)
            .min()?;
        delta = delta.checked_add((m - n).checked_mul(h + 1)?)?;
        n = m;
        for c in input.iter().map(|c| u32::from(*c)) {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias {
                        TMIN
                    } else if k >= bias + TMAX {
                        TMAX
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    out.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                out.push(digit(q));
                bias = adapt(delta, h + 1, h == basic);
                delta = 0;
                h += 1;
            }
        }
        delta = delta.checked_add(1)?;
        n += 1;
    }
    Some(out)
}

/// Browsers, by app id (a desktop id, a Wayland app id or a Flatpak id):
/// their documents are sites. Compared without case.
pub const BROWSERS: &[&str] = &[
    "firefox",
    "firefox-esr",
    "firefox_firefox",
    "org.mozilla.firefox",
    "librewolf",
    "io.gitlab.librewolf-community",
    "chromium",
    "chromium-browser",
    "chromium_chromium",
    "org.chromium.Chromium",
    "google-chrome",
    "google-chrome-stable",
    "google-chrome-beta",
    "google-chrome-unstable",
    "com.google.Chrome",
    "brave-browser",
    "com.brave.Browser",
    "microsoft-edge",
    "microsoft-edge-stable",
    "com.microsoft.Edge",
    "vivaldi-stable",
    "com.vivaldi.Vivaldi",
    "opera",
    "com.opera.Opera",
    "org.gnome.Epiphany",
];

/// Whether `app_id` is a browser (see [`BROWSERS`]).
pub fn is_browser(app_id: &str) -> bool {
    let id = app_id.trim();
    let id = id.strip_suffix(".desktop").unwrap_or(id);
    !id.is_empty() && BROWSERS.iter().any(|b| b.eq_ignore_ascii_case(id))
}

/// Sites never read, whatever the person says: password managers' web
/// pages. `never-show.toml`'s `sites` adds to them.
pub const NEVER_SHOW_SITES: &[&str] = &[
    "https://vault.bitwarden.com",
    "https://vault.bitwarden.eu",
    "https://my.1password.com",
    "https://my.1password.eu",
    "https://my.1password.ca",
    "https://passwords.google.com",
    "https://lastpass.com",
    "https://keepersecurity.com",
    "https://app.dashlane.com",
    "https://pass.proton.me",
];

/// The name of a document inside a page that the page's own rights don't
/// cover (another site's frame, or one with no site): one closed node,
/// nothing in it read.
pub fn closed_frame_name(site: Option<&Site>) -> String {
    match site {
        Some(s) => format!("Part of this page belongs to {}", s.host()),
        None => "Part of this page can't be read".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(url: &str) -> Option<String> {
        Site::from_url(url).map(|s| s.as_str().to_string())
    }

    #[test]
    fn punycode_matches_the_rfc() {
        let p = |s: &str| punycode(&s.chars().collect::<Vec<_>>()).unwrap();
        assert_eq!(p("bücher"), "bcher-kva");
        assert_eq!(p("пример"), "e1afmkfd");
        assert_eq!(p("аpple"), "pple-43d");
    }

    #[test]
    fn the_port_is_kept_only_when_unusual() {
        assert_eq!(
            site("https://example.com:443/x").as_deref(),
            Some("https://example.com")
        );
        assert_eq!(
            site("https://example.com:8443/x").as_deref(),
            Some("https://example.com:8443")
        );
        assert_eq!(
            site("http://localhost:80/").as_deref(),
            Some("http://localhost")
        );
        assert_eq!(site("https://example.com:0/"), None);
        assert_eq!(site("https://example.com:99999/"), None);
        assert_eq!(site("https://example.com:4x3/"), None);
    }

    #[test]
    fn parse_takes_only_the_one_form() {
        assert!(Site::parse("https://mail.example.com").is_some());
        assert!(Site::parse("https://Mail.example.com").is_none());
        assert!(Site::parse("https://mail.example.com/").is_none());
        assert!(Site::parse("https://mail.example.com:443").is_none());
        assert!(Site::parse("http://mail.example.com").is_none());
    }

    #[test]
    fn browsers_are_known_by_app_id() {
        assert!(is_browser("firefox"));
        assert!(is_browser("org.mozilla.firefox"));
        assert!(is_browser("Firefox.desktop"));
        assert!(is_browser("com.google.Chrome"));
        assert!(!is_browser("org.pikkoos.Notes"));
        assert!(!is_browser("code"));
        assert!(!is_browser(""));
    }

    #[test]
    fn never_show_sites_are_written_as_sites() {
        for s in NEVER_SHOW_SITES {
            assert!(Site::parse(s).is_some(), "{s}");
        }
    }
}
