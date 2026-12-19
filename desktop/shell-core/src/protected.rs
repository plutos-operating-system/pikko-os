//! The protected-surface registry: where the shell's own approval cards,
//! banners, native secret prompt and command bar are on the screen, in
//! layout points (the compositor's output coordinates). Computer control
//! (Task 20's guard) reads [`ProtectedRegistry::snapshot`] and never
//! touches, captures or reads anything inside those rectangles.
//!
//! Who produces the rectangles:
//! - web surfaces report them (`surface_set_protected_rects`, CSS pixels
//!   relative to the surface); the host adds the surface's origin
//!   ([`ProtectedRegistry::set_web`]);
//! - native windows register one rectangle ([`ProtectedRegistry::set_native`])
//!   and drop it when they unmap ([`ProtectedRegistry::remove`]);
//! - a mapped surface of a protected kind that has not reported within
//!   [`REPORT_GRACE`], or that reports garbage, counts as its whole input
//!   region ([`ProtectedRegistry::mark_surface_mapped`]): the registry fails
//!   toward protecting more, never less.
//!
//! Pure: no GTK, no clock of its own (callers pass `now`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How long a mapped surface may stay silent before its input region counts.
pub const REPORT_GRACE: Duration = Duration::from_millis(250);
/// The most rectangles one surface may report; more than this and the
/// surface counts as its whole region.
pub const MAX_RECTS: usize = 64;
/// A report may reach this far (layout points) past the surface's input
/// region before it counts as garbage.
const SLACK: f64 = 16.0;
/// With no input region known yet, nothing beyond this is believed.
const MAX_EXTENT: f64 = 32_768.0;

/// A point in layout points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A rectangle in layout points (`x`, `y` top left).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Rect { x, y, w, h }
    }

    /// Finite and with a positive size.
    fn is_sound(&self) -> bool {
        [self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite())
            && self.w > 0.0
            && self.h > 0.0
    }

    fn translated(&self, by: Point) -> Rect {
        Rect::new(self.x + by.x, self.y + by.y, self.w, self.h)
    }

    fn right(&self) -> f64 {
        self.x + self.w
    }

    fn bottom(&self) -> f64 {
        self.y + self.h
    }
}

/// The smallest rectangle holding every sound rectangle of `rects`.
fn bounds(rects: &[Rect]) -> Option<Rect> {
    let mut it = rects.iter().filter(|r| r.is_sound());
    let first = *it.next()?;
    let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.right(), first.bottom());
    for q in it {
        l = l.min(q.x);
        t = t.min(q.y);
        r = r.max(q.right());
        b = b.max(q.bottom());
    }
    Some(Rect::new(l, t, r - l, b - t))
}

/// One protected rectangle in a snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct ProtectedRect {
    /// The surface name or native id it belongs to.
    pub id: String,
    /// `card`, `banner`, `secret prompt` or `bar`.
    pub what: String,
    pub rect: Rect,
}

/// What Task 20's guard gets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub rects: Vec<ProtectedRect>,
    /// The keyboard is in a window that holds protected rectangles.
    pub protected_focus: bool,
}

/// What a protected web surface's rectangles are called, `None` for a
/// surface that is not of a protected kind.
pub fn web_what(surface: &str) -> Option<&'static str> {
    match surface {
        "dock" | "home" | "ringing" => Some("card"),
        "banners" => Some("banner"),
        // Exists in test-hooks builds only; the rig uses it as a surface
        // whose reports it can switch off.
        "test_page" => Some("card"),
        _ => None,
    }
}

#[derive(Debug, Clone)]
enum Report {
    /// Nothing reported yet.
    None,
    /// What the page said (possibly empty: none remain), surface-local.
    Rects { rects: Vec<Rect>, what: String },
}

impl Web {
    /// The report in layout points, or `None` when it can't be believed.
    fn believed(&self, rects: &[Rect]) -> Option<Vec<Rect>> {
        let o = self.origin;
        if !(o.x.is_finite() && o.y.is_finite())
            || rects.len() > MAX_RECTS
            || rects.iter().any(|r| !r.is_sound())
        {
            return None;
        }
        let placed: Vec<Rect> = rects.iter().map(|r| r.translated(o)).collect();
        let off = |r: &Rect| match bounds(&self.input) {
            Some(b) => {
                r.x < b.x - SLACK
                    || r.y < b.y - SLACK
                    || r.right() > b.right() + SLACK
                    || r.bottom() > b.bottom() + SLACK
            }
            None => {
                r.x.abs() > MAX_EXTENT
                    || r.y.abs() > MAX_EXTENT
                    || r.w > MAX_EXTENT
                    || r.h > MAX_EXTENT
            }
        };
        if placed.iter().any(off) {
            None
        } else {
            Some(placed)
        }
    }
}

#[derive(Debug, Clone)]
struct Web {
    origin: Point,
    report: Report,
    /// Input region in layout points, once the surface is mapped.
    input: Vec<Rect>,
    mapped_at: Option<Instant>,
}

#[derive(Debug, Clone)]
struct Native {
    what: String,
    rect: Rect,
}

#[derive(Debug, Default)]
pub struct ProtectedRegistry {
    web: BTreeMap<String, Web>,
    native: BTreeMap<String, Native>,
    focused: BTreeMap<String, bool>,
}

impl ProtectedRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn web_entry(&mut self, surface: &str) -> &mut Web {
        self.web.entry(surface.to_owned()).or_insert(Web {
            origin: Point::default(),
            report: Report::None,
            input: Vec::new(),
            mapped_at: None,
        })
    }

    /// A web surface reported `rects` (surface-local, CSS pixels as the
    /// bridge carries them); `origin` is the surface's place in layout
    /// points. An empty list means none remain. Reports are judged when
    /// read ([`ProtectedRegistry::snapshot`]): garbage (not finite, no
    /// size, far off the surface, a surface with no known place) or more
    /// than [`MAX_RECTS`] makes the surface count as its input region.
    pub fn set_web(
        &mut self,
        surface: &str,
        origin: Point,
        rects: &[Rect],
        what: &str,
        _now: Instant,
    ) {
        let entry = self.web_entry(surface);
        entry.origin = origin;
        // Kept just past the cap: enough to know it was passed.
        let kept = rects.iter().copied().take(MAX_RECTS + 1).collect();
        entry.report = Report::Rects {
            rects: kept,
            what: what.to_owned(),
        };
    }

    /// The surface moved (its window grew from a bottom edge, the output
    /// changed): what it reported moves with it, since the rectangles are
    /// kept relative to the surface. A place that is not a place (not
    /// finite) makes the report unusable until a real one comes.
    pub fn set_origin(&mut self, surface: &str, origin: Point) {
        if let Some(w) = self.web.get_mut(surface) {
            w.origin = origin;
        }
    }

    /// A native window is on screen at `rect` (layout points).
    pub fn set_native(&mut self, id: &str, what: &str, rect: Rect) {
        self.native.insert(
            id.to_owned(),
            Native {
                what: what.to_owned(),
                rect,
            },
        );
    }

    /// The surface or native window is gone (or unmapped): its rectangles
    /// and its focus go with it.
    pub fn remove(&mut self, id: &str) {
        self.web.remove(id);
        self.native.remove(id);
        self.focused.remove(id);
    }

    /// `id`'s window holds (or no longer holds) the keyboard.
    pub fn set_keyboard_focus(&mut self, id: &str, focused: bool) {
        if focused {
            self.focused.insert(id.to_owned(), true);
        } else {
            self.focused.remove(id);
        }
    }

    /// `surface` is on screen with this input region (layout points). The
    /// first call starts its 250 ms to report; later ones only refresh the
    /// region. Surfaces of kinds that are not protected are ignored.
    pub fn mark_surface_mapped(
        &mut self,
        surface: &str,
        input_rects_in_layout: &[Rect],
        now: Instant,
    ) {
        if web_what(surface).is_none() {
            return;
        }
        let entry = self.web_entry(surface);
        entry.input = input_rects_in_layout
            .iter()
            .copied()
            .filter(Rect::is_sound)
            .collect();
        entry.mapped_at.get_or_insert(now);
    }

    /// Everything protected now.
    pub fn snapshot(&self, now: Instant) -> Snapshot {
        let mut rects = Vec::new();
        let mut holders: Vec<&str> = Vec::new();
        for (id, w) in &self.web {
            let before = rects.len();
            // One rectangle per input rectangle, so a dock's empty strip
            // is not claimed beyond its own region.
            let region = |what: &str, out: &mut Vec<ProtectedRect>| {
                for r in &w.input {
                    out.push(ProtectedRect {
                        id: id.clone(),
                        what: what.to_owned(),
                        rect: *r,
                    });
                }
            };
            match &w.report {
                Report::Rects { rects: r, what } => match w.believed(r) {
                    Some(placed) => {
                        for q in placed {
                            rects.push(ProtectedRect {
                                id: id.clone(),
                                what: what.clone(),
                                rect: q,
                            });
                        }
                    }
                    None => region(what, &mut rects),
                },
                Report::None => {
                    let silent = w
                        .mapped_at
                        .is_some_and(|t| now.saturating_duration_since(t) >= REPORT_GRACE);
                    if silent {
                        region(web_what(id).unwrap_or("card"), &mut rects);
                    }
                }
            }
            if rects.len() > before {
                holders.push(id);
            }
        }
        for (id, n) in &self.native {
            rects.push(ProtectedRect {
                id: id.clone(),
                what: n.what.clone(),
                rect: n.rect,
            });
            holders.push(id);
        }
        let protected_focus = holders.iter().any(|id| self.focused.contains_key(*id));
        Snapshot {
            rects,
            protected_focus,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x, y, w, h)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_assistant_cant_press_the_card_of_what_rings() {
        assert_eq!(web_what("ringing"), Some("card"));
    }

    #[test]
    fn web_rect_gets_the_surface_origin_added() {
        let now = t0();
        let mut reg = ProtectedRegistry::new();
        reg.set_web(
            "banners",
            Point { x: 1440.0, y: 40.0 },
            &[r(10.0, 5.0, 300.0, 80.0)],
            "banner",
            now,
        );
        let s = reg.snapshot(now);
        assert_eq!(s.rects.len(), 1);
        assert_eq!(s.rects[0].rect, r(1450.0, 45.0, 300.0, 80.0));
        assert_eq!(s.rects[0].what, "banner");
        assert_eq!(s.rects[0].id, "banners");
    }

    #[test]
    fn native_rect_is_stored_and_removed() {
        let now = t0();
        let mut reg = ProtectedRegistry::new();
        reg.set_native(
            "secret-prompt",
            "secret prompt",
            r(500.0, 300.0, 400.0, 200.0),
        );
        let s = reg.snapshot(now);
        assert_eq!(s.rects.len(), 1);
        assert_eq!(s.rects[0].what, "secret prompt");
        assert_eq!(s.rects[0].rect, r(500.0, 300.0, 400.0, 200.0));
        reg.remove("secret-prompt");
        assert!(reg.snapshot(now).rects.is_empty());
    }

    #[test]
    fn unreported_mapped_surface_falls_back_to_its_input_region_after_250ms() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("dock", &[r(0.0, 800.0, 1440.0, 100.0)], t);
        assert!(reg.snapshot(t + ms(249)).rects.is_empty());
        let s = reg.snapshot(t + ms(250));
        assert_eq!(s.rects.len(), 1);
        assert_eq!(s.rects[0].rect, r(0.0, 800.0, 1440.0, 100.0));
        assert_eq!(s.rects[0].what, "card");
        // A report ends the fallback, even an empty one.
        reg.set_web("dock", Point { x: 0.0, y: 800.0 }, &[], "card", t + ms(300));
        assert!(reg.snapshot(t + ms(400)).rects.is_empty());
    }

    #[test]
    fn unprotected_kinds_are_never_covered_by_the_fallback() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("menu_bar", &[r(0.0, 0.0, 1440.0, 32.0)], t);
        assert!(reg.snapshot(t + ms(1000)).rects.is_empty());
    }

    #[test]
    fn garbage_report_falls_back_to_the_input_region() {
        let t = t0();
        let input = [r(0.0, 0.0, 1440.0, 120.0)];
        for bad in [
            r(f64::NAN, 0.0, 10.0, 10.0),
            r(0.0, 0.0, -5.0, 10.0),
            r(0.0, 0.0, 0.0, 10.0),
            r(f64::INFINITY, 0.0, 10.0, 10.0),
            // far outside the output
            r(9000.0, 9000.0, 10.0, 10.0),
            r(-5000.0, 0.0, 10.0, 10.0),
        ] {
            let mut reg = ProtectedRegistry::new();
            reg.mark_surface_mapped("banners", &input, t);
            reg.set_web("banners", Point::default(), &[bad], "banner", t);
            let s = reg.snapshot(t);
            assert_eq!(s.rects.len(), 1, "{bad:?}");
            assert_eq!(s.rects[0].rect, input[0], "{bad:?}");
        }
        // One bad rectangle among good ones spoils the whole report.
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("banners", &input, t);
        reg.set_web(
            "banners",
            Point::default(),
            &[r(10.0, 10.0, 100.0, 50.0), r(0.0, 0.0, f64::NAN, 4.0)],
            "banner",
            t,
        );
        assert_eq!(reg.snapshot(t).rects[0].rect, input[0]);
    }

    #[test]
    fn garbage_with_no_region_known_protects_nothing_it_cannot_place() {
        // No input region yet: there is nothing to fall back to, but the
        // fallback appears the moment the surface maps.
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.set_web(
            "banners",
            Point::default(),
            &[r(0.0, 0.0, f64::NAN, 4.0)],
            "banner",
            t,
        );
        assert!(reg.snapshot(t).rects.is_empty());
        reg.mark_surface_mapped("banners", &[r(0.0, 0.0, 400.0, 100.0)], t);
        assert_eq!(reg.snapshot(t).rects.len(), 1);
    }

    #[test]
    fn removed_surface_drops_its_rects() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("banners", &[r(0.0, 0.0, 400.0, 100.0)], t);
        reg.set_web(
            "banners",
            Point::default(),
            &[r(10.0, 10.0, 100.0, 50.0)],
            "banner",
            t,
        );
        reg.set_keyboard_focus("banners", true);
        assert_eq!(reg.snapshot(t).rects.len(), 1);
        reg.remove("banners");
        let s = reg.snapshot(t + ms(1000));
        assert!(s.rects.is_empty());
        assert!(!s.protected_focus);
    }

    #[test]
    fn protected_focus_follows_the_window_that_holds_protected_rects() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.set_native(
            "secret-prompt",
            "secret prompt",
            r(500.0, 300.0, 400.0, 200.0),
        );
        assert!(!reg.snapshot(t).protected_focus);
        reg.set_keyboard_focus("secret-prompt", true);
        assert!(reg.snapshot(t).protected_focus);
        reg.set_keyboard_focus("secret-prompt", false);
        assert!(!reg.snapshot(t).protected_focus);
        // The keyboard in a window with nothing protected is not protected.
        reg.set_keyboard_focus("some-app", true);
        assert!(!reg.snapshot(t).protected_focus);
        // A dock that has reported no card holds nothing, even focused.
        reg.set_web("dock", Point::default(), &[], "card", t);
        reg.set_keyboard_focus("dock", true);
        assert!(!reg.snapshot(t).protected_focus);
        reg.set_web(
            "dock",
            Point::default(),
            &[r(0.0, 0.0, 300.0, 100.0)],
            "card",
            t,
        );
        assert!(reg.snapshot(t).protected_focus);
    }

    #[test]
    fn moving_a_surface_moves_its_reported_rects() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.set_web(
            "dock",
            Point { x: 0.0, y: 800.0 },
            &[r(10.0, 20.0, 300.0, 70.0)],
            "card",
            t,
        );
        reg.set_origin("dock", Point { x: 0.0, y: 700.0 });
        assert_eq!(reg.snapshot(t).rects[0].rect, r(10.0, 720.0, 300.0, 70.0));
        // Not a place: the report cannot be trusted, the region stands in.
        reg.mark_surface_mapped("dock", &[r(0.0, 700.0, 1440.0, 200.0)], t);
        reg.set_origin(
            "dock",
            Point {
                x: f64::NAN,
                y: 0.0,
            },
        );
        assert_eq!(reg.snapshot(t).rects[0].rect, r(0.0, 700.0, 1440.0, 200.0));
    }

    #[test]
    fn a_report_made_before_the_place_is_known_counts_once_it_is() {
        let t = t0();
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("banners", &[r(1040.0, 32.0, 400.0, 300.0)], t);
        let nowhere = Point {
            x: f64::NAN,
            y: f64::NAN,
        };
        reg.set_web(
            "banners",
            nowhere,
            &[r(10.0, 5.0, 300.0, 80.0)],
            "banner",
            t,
        );
        // Not believed: the region stands in.
        assert_eq!(reg.snapshot(t).rects[0].rect, r(1040.0, 32.0, 400.0, 300.0));
        reg.set_origin("banners", Point { x: 1040.0, y: 32.0 });
        assert_eq!(reg.snapshot(t).rects[0].rect, r(1050.0, 37.0, 300.0, 80.0));
    }

    #[test]
    fn rect_count_is_capped_and_overflow_becomes_the_whole_region() {
        let t = t0();
        let input = [r(0.0, 0.0, 1440.0, 900.0)];
        let mut reg = ProtectedRegistry::new();
        reg.mark_surface_mapped("banners", &input, t);
        let many: Vec<Rect> = (0..MAX_RECTS).map(|i| r(i as f64, 0.0, 1.0, 1.0)).collect();
        reg.set_web("banners", Point::default(), &many, "banner", t);
        assert_eq!(reg.snapshot(t).rects.len(), MAX_RECTS);
        let too_many: Vec<Rect> = (0..=MAX_RECTS)
            .map(|i| r(i as f64, 0.0, 1.0, 1.0))
            .collect();
        reg.set_web("banners", Point::default(), &too_many, "banner", t);
        let s = reg.snapshot(t);
        assert_eq!(s.rects.len(), 1);
        assert_eq!(s.rects[0].rect, input[0]);
    }
}
