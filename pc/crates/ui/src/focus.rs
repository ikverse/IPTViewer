//! The focus engine: a line-for-line port of `move()`, `setFocus()`, `focusAct()` and
//! `focusDefault()` in mockup/src/big-screen.js.
//!
//! Every focusable control reports its rectangle (stage pixels) and the scrolling area it
//! sits in. The mockup measures in screen pixels and multiplies its constants by the stage
//! scale; here everything is already in 1920x1080 stage units, so the scale is 1.

use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub fid: String,
    /// vertical scrolling area (`.scroll`) or "top" for the top bar; "" for none
    pub zone: String,
    /// sideways scrolling row (`.tabs.filters`); "" for none
    pub hzone: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub zid: String,
    pub horizontal: bool,
    /// `data-m`: how close to the edge the focused control may come before the area scrolls
    pub margin: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub content_w: f32,
    pub content_h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// "scope/act#n" -> "scope"
pub fn scope_of(fid: &str) -> &str {
    fid.split('/').next().unwrap_or("")
}

/// "scope/act#n" -> "act"
pub fn act_of(fid: &str) -> &str {
    let rest = fid.split_once('/').map(|x| x.1).unwrap_or(fid);
    rest.split('#').next().unwrap_or(rest)
}

/// What the controls on screen reported, plus the scroll offsets the engine keeps.
///
/// Controls report themselves when they are created and whenever they move. They report
/// where they sit with their scrolling areas unscrolled (`zone` and `hzone` at offset 0), so
/// scrolling sends nothing; `on_screen` takes the current offsets off. A report can
/// outlive its control (a screen that was closed), so only the ids the controller handed
/// out for what is drawn now (`alive`, per scope) count.
#[derive(Default, Debug)]
pub struct Registry {
    pub items: Vec<Item>,
    pub zones: HashMap<String, Zone>,
    pub offsets: HashMap<String, f32>,
    alive: HashMap<String, HashSet<String>>,
    /// focused before it was drawn: scroll to it once it reports where it is
    pub pending_scroll: Option<String>,
}

impl Registry {
    pub fn clear_reports(&mut self) {
        self.items.clear();
        self.zones.clear();
    }

    /// Store a report. Returns true when it is the control waiting to be scrolled into view.
    pub fn add_item(&mut self, it: Item) -> bool {
        let pending = self.pending_scroll.as_deref() == Some(it.fid.as_str());
        if let Some(old) = self.items.iter_mut().find(|x| x.fid == it.fid) {
            *old = it;
        } else {
            self.items.push(it);
        }
        pending
    }

    pub fn add_zone(&mut self, z: Zone) {
        self.zones.insert(z.zid.clone(), z);
    }

    /// The ids drawn now in one scope (replaces what was there).
    pub fn set_alive(&mut self, scope: &str, fids: HashSet<String>) {
        self.alive.insert(scope.to_string(), fids);
    }

    pub fn is_alive(&self, fid: &str) -> bool {
        self.alive.get(scope_of(fid)).is_some_and(|s| s.contains(fid))
    }

    pub fn alive_of(&self, scope: &str) -> Vec<String> {
        self.alive.get(scope).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    /// An id with this act that is drawn now but has not reported yet.
    pub fn alive_act(&self, scopes: &[&str], act: &str) -> Option<String> {
        scopes.iter().filter_map(|s| self.alive.get(*s)).flat_map(|s| s.iter()).filter(|f| act_of(f) == act).min().cloned()
    }

    pub fn offset(&self, zid: &str) -> f32 {
        self.offsets.get(zid).copied().unwrap_or(0.0)
    }

    /// A report moved to where the control is on screen now: its sideways row's offset
    /// off x, its scrolling area's off y ("top" and "" never scroll).
    pub fn on_screen(&self, it: &Item) -> Item {
        let mut it = it.clone();
        if !it.hzone.is_empty() {
            it.x -= self.offset(&it.hzone);
        }
        if !it.zone.is_empty() && it.zone != "top" {
            it.y -= self.offset(&it.zone);
        }
        it
    }

    /// Where a control is on screen now, if it reported.
    pub fn item(&self, fid: &str) -> Option<Item> {
        self.items.iter().rev().find(|i| i.fid == fid).map(|i| self.on_screen(i))
    }

    /// The controls of the layers that can take focus now, in reading order
    /// (top to bottom, then left to right), standing in for the mockup's DOM order.
    pub fn focusables(&self, scopes: &[&str]) -> Vec<Item> {
        let mut v: Vec<Item> = self.items.iter().filter(|i| scopes.contains(&scope_of(&i.fid)) && self.is_alive(&i.fid)).map(|i| self.on_screen(i)).collect();
        v.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap().then(a.x.partial_cmp(&b.x).unwrap()));
        v
    }

    /// move(): the nearest control in that direction. None when there is nothing there
    /// (the end of a row is the end). `current` must be in `list` or the caller falls back
    /// to the default focus, as the mockup does.
    pub fn best_in_direction(&self, scopes: &[&str], current: &str, dir: Dir) -> Option<String> {
        let list = self.focusables(scopes);
        let cur = list.iter().find(|i| i.fid == current)?;
        let horiz = matches!(dir, Dir::Left | Dir::Right);
        let (al, at, ar, ab) = (cur.x, cur.y, cur.x + cur.w, cur.y + cur.h);
        let mut best: Option<&Item> = None;
        let mut best_score = f32::INFINITY;
        let mut best_zone = false;
        for el in &list {
            if el.fid == cur.fid {
                continue;
            }
            let (bl, bt, br, bb) = (el.x, el.y, el.x + el.w, el.y + el.h);
            let same = !horiz && el.zone == cur.zone;
            if best_zone && !same {
                continue;
            }
            let gap = match dir {
                Dir::Right => bl - ar,
                Dir::Left => al - br,
                Dir::Down => bt - ab,
                Dir::Up => at - bb,
            };
            if gap < -6.0 {
                continue;
            }
            let off = if horiz { (at.max(bt) - ab.min(bb)).max(0.0) } else { (al.max(bl) - ar.min(br)).max(0.0) };
            if horiz && off > 0.0 {
                continue; // left/right never jump to another row: the end of a row is the end
            }
            let align = if horiz { (at - bt).abs() } else { (al - bl).abs() };
            let s = gap.max(0.0) + off * 4.0 + if off != 0.0 { 400.0 } else { 0.0 } + align * 0.05;
            if s < best_score || (same && !best_zone) {
                best_score = s;
                best = Some(el);
                best_zone = same;
            }
        }
        best.map(|b| b.fid.clone())
    }

    /// The scrolling half of setFocus(): sideways rows keep the control 60px from their
    /// edges; vertical areas keep it `data-m` from theirs; the hero scrolls Home to the top.
    /// Returns true when an offset changed.
    pub fn scroll_into_view(&mut self, fid: &str, in_hero: bool) -> bool {
        let Some(it) = self.items.iter().find(|i| i.fid == fid).map(|i| self.on_screen(i)) else { return false };
        let mut changed = false;
        if !it.hzone.is_empty() {
            if let Some(z) = self.zones.get(&it.hzone).cloned() {
                let off = self.offset(&z.zid);
                let l = it.x - z.x + off;
                let r = l + it.w;
                let mut n = off;
                if l < off + 60.0 {
                    n = l - 60.0;
                } else if r > off + z.w - 60.0 {
                    n = r - z.w + 60.0;
                }
                n = n.clamp(0.0, (z.content_w - z.w).max(0.0));
                if (n - off).abs() > 0.01 {
                    self.offsets.insert(z.zid.clone(), n);
                    changed = true;
                }
            }
        }
        if !it.zone.is_empty() && it.zone != "top" {
            if let Some(z) = self.zones.get(&it.zone).cloned() {
                let off = self.offset(&z.zid);
                let mut n = off;
                if in_hero {
                    n = 0.0;
                } else {
                    let top = it.y - z.y;
                    let bot = top + it.h;
                    let m = z.margin;
                    if top < m {
                        n += top - m;
                    } else if bot > z.h - m {
                        n += bot - (z.h - m);
                    }
                }
                n = n.clamp(0.0, (z.content_h - z.h).max(0.0));
                if (n - off).abs() > 0.01 {
                    self.offsets.insert(z.zid.clone(), n);
                    changed = true;
                }
            }
        }
        changed
    }

    /// Mouse wheel over a scrolling area (the browser's own scrolling in the mockup).
    pub fn wheel(&mut self, zid: &str, delta: f32) -> bool {
        let Some(z) = self.zones.get(zid).cloned() else { return false };
        let off = self.offset(zid);
        let max = if z.horizontal { z.content_w - z.w } else { z.content_h - z.h }.max(0.0);
        let n = (off - delta).clamp(0.0, max);
        if (n - off).abs() > 0.01 {
            self.offsets.insert(zid.to_string(), n);
            true
        } else {
            false
        }
    }

    /// focusAct(): the first control (reading order) whose act is `act`.
    pub fn find_act(&self, scopes: &[&str], act: &str) -> Option<String> {
        self.focusables(scopes).into_iter().find(|i| act_of(&i.fid) == act).map(|i| i.fid.clone())
    }

    pub fn contains(&self, scopes: &[&str], fid: &str) -> bool {
        scopes.contains(&scope_of(fid)) && self.is_alive(fid) && self.items.iter().any(|i| i.fid == fid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(fid: &str, zone: &str, x: f32, y: f32, w: f32, h: f32) -> Item {
        Item { fid: fid.into(), zone: zone.into(), hzone: String::new(), x, y, w, h }
    }

    fn reg(items: Vec<Item>) -> Registry {
        let mut r = Registry::default();
        r.set_alive("s", items.iter().map(|i| i.fid.clone()).collect());
        for i in items {
            r.add_item(i);
        }
        r
    }

    #[test]
    fn left_right_stop_at_the_end_of_a_row() {
        let r = reg(vec![item("s/a", "z", 0.0, 0.0, 100.0, 100.0), item("s/b", "z", 124.0, 0.0, 100.0, 100.0), item("s/c", "z", 0.0, 140.0, 100.0, 100.0)]);
        assert_eq!(r.best_in_direction(&["s"], "s/b", Dir::Right), None);
        assert_eq!(r.best_in_direction(&["s"], "s/a", Dir::Right).as_deref(), Some("s/b"));
        assert_eq!(r.best_in_direction(&["s"], "s/b", Dir::Left).as_deref(), Some("s/a"));
        assert_eq!(r.best_in_direction(&["s"], "s/b", Dir::Down).as_deref(), Some("s/c"));
    }

    #[test]
    fn up_down_prefer_the_same_scrolling_area() {
        let r = reg(vec![
            item("s/top", "top", 0.0, 0.0, 100.0, 50.0),
            item("s/a", "list", 500.0, 100.0, 100.0, 50.0),
            item("s/b", "list", 500.0, 300.0, 100.0, 50.0),
            item("s/near", "", 0.0, 160.0, 100.0, 50.0),
        ]);
        // from a, down goes to b in the same list even though "near" is closer
        assert_eq!(r.best_in_direction(&["s"], "s/a", Dir::Down).as_deref(), Some("s/b"));
        // from a, up leaves the list only because nothing in it is above
        assert_eq!(r.best_in_direction(&["s"], "s/a", Dir::Up).as_deref(), Some("s/top"));
    }

    #[test]
    fn closed_screens_do_not_count() {
        let mut r = reg(vec![item("s/a", "", 0.0, 0.0, 100.0, 100.0), item("s/b", "", 124.0, 0.0, 100.0, 100.0)]);
        r.set_alive("s", ["s/a".to_string()].into());
        assert_eq!(r.best_in_direction(&["s"], "s/a", Dir::Right), None);
        assert!(!r.contains(&["s"], "s/b"));
    }

    #[test]
    fn ids() {
        assert_eq!(scope_of("home/detail:m3#r2"), "home");
        assert_eq!(act_of("home/detail:m3#r2"), "detail:m3");
        assert_eq!(act_of("top/go:home"), "go:home");
    }
}
