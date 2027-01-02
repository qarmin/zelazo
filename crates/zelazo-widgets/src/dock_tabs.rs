//! Where the tabs of a dock stand and where a dragged one lands. A tab is as wide as its title, within limits, measured
//! in the view, so the dock knows the place of each without the layout.

use std::collections::BTreeMap;

use zelazo_app::{Space, ViewCx};
use zelazo_ir::{WritingDirection, tokens::typography};
use zelazo_layout::{Point, Rect};

use crate::dock_state::{DockZone, GroupPlace};

/// In the theme's own size of text; a user's larger text makes the tabs higher.
pub const DOCK_TAB_HEIGHT: f32 = 30.0;
/// The narrowest and widest tab (Qt `QTabBar`, VS Code); a longer title ends in an ellipsis.
pub const DOCK_TAB_WIDTHS: (f32, f32) = (64.0, 200.0);
/// The width of a tab when the runtime has no text engine to measure its title.
const UNMEASURED_TAB: f32 = 120.0;
pub(crate) const TAB_GAP: f32 = 2.0;
/// The line that shows between which tabs a dragged one lands.
const MARK: f32 = 4.0;
/// How far into a group, as a share of its size, a drop still splits it rather than joining its tabs.
const EDGE: f32 = 0.25;

/// Where the tab of every panel stands, in dock coordinates; one scrolled out of its row lies outside its group.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockTabs {
    tabs: BTreeMap<String, Rect>,
    direction: WritingDirection,
    height: f32,
}

impl DockTabs {
    /// The tabs of `groups`, `height` high, side by side the way the text runs, `width` giving each panel's tab width and `scrolled` how
    /// far the row of a group is scrolled from its left end.
    pub fn new(
        groups: &[GroupPlace],
        direction: WritingDirection,
        height: f32,
        width: impl Fn(&str) -> f32,
        scrolled: impl Fn(&GroupPlace) -> f32,
    ) -> Self {
        let mut tabs = BTreeMap::new();
        for group in groups {
            let widths: Vec<f32> = group.panels.iter().map(|panel| width(panel)).collect();
            let gaps = TAB_GAP * widths.len().saturating_sub(1) as f32;
            let row = (widths.iter().sum::<f32>() + gaps).max(group.rect.width);
            let from = group.rect.x - scrolled(group).min(row - group.rect.width).max(0.0);
            let mut along = 0.0;
            for (panel, width) in group.panels.iter().zip(widths) {
                let left = match direction {
                    WritingDirection::Ltr => along,
                    WritingDirection::Rtl => row - along - width,
                };
                tabs.insert(panel.clone(), Rect::new(from + left, group.rect.y, width, height));
                along += width + TAB_GAP;
            }
        }
        Self {
            tabs,
            direction,
            height,
        }
    }

    pub fn get(&self, panel: &str) -> Option<Rect> {
        self.tabs.get(panel).copied()
    }

    fn bar(&self, group: &GroupPlace) -> Rect {
        Rect {
            height: self.height.min(group.rect.height),
            ..group.rect
        }
    }

    /// Whether the middle of the tab of `panel` comes before `x`, the way the text runs.
    fn before(&self, panel: &str, x: f32) -> bool {
        self.get(panel).is_some_and(|tab| {
            let middle = tab.x + tab.width / 2.0;
            match self.direction {
                WritingDirection::Ltr => middle < x,
                WritingDirection::Rtl => middle > x,
            }
        })
    }
}

/// How wide the tab of a title is: the title, a close button `close` wide and the padding, within [`DOCK_TAB_WIDTHS`].
pub(crate) fn tab_width(cx: &ViewCx, title: &str, close: f32) -> f32 {
    let Some(text) = cx.text_width(title, typography::BODY) else {
        return UNMEASURED_TAB;
    };
    let room = 2.0 * cx.space(Space::Sm) + cx.space(Space::Xs) + close;
    let (least, most) = DOCK_TAB_WIDTHS;
    (text + room).ceil().clamp(least, cx.beside_text(most))
}

/// Whether `x`, `y` is on the row of tabs that has the tab of `panel`.
pub(crate) fn on_own_bar(groups: &[GroupPlace], tabs: &DockTabs, panel: &str, x: f32, y: f32) -> bool {
    let own = groups.iter().find(|group| group.panels.iter().any(|p| p == panel));
    own.is_some_and(|group| tabs.bar(group).contains(Point { x, y }))
}

/// Where a tab dropped at `x`, `y` (dock coordinates) lands: the group under the point, named by a panel of it
/// other than `moving`, and the zone. `None` where nothing can take it, such as the tab's own group alone, or where it
/// would stay in its place.
pub fn drop_zone(groups: &[GroupPlace], tabs: &DockTabs, moving: &str, x: f32, y: f32) -> Option<(String, DockZone)> {
    let group = groups.iter().find(|group| group.rect.contains(Point { x, y }))?;
    if tabs.bar(group).contains(Point { x, y }) {
        return place_among(group, tabs, moving, x);
    }
    let onto = group.panels.iter().find(|panel| *panel != moving)?.clone();
    let r = group.rect;
    let (u, v) = ((x - r.x) / r.width.max(1.0), (y - r.y) / r.height.max(1.0));
    let edges = [
        (u, DockZone::Left),
        (1.0 - u, DockZone::Right),
        (v, DockZone::Top),
        (1.0 - v, DockZone::Bottom),
    ];
    let (distance, zone) =
        edges.into_iter().fold(
            (f32::MAX, DockZone::Center),
            |best, edge| if edge.0 < best.0 { edge } else { best },
        );
    Some((onto, if distance < EDGE { zone } else { DockZone::Center }))
}

/// The place among the tabs of `group` nearest to `x`.
fn place_among(group: &GroupPlace, tabs: &DockTabs, moving: &str, x: f32) -> Option<(String, DockZone)> {
    let stands_at = group.panels.iter().position(|panel| panel == moving);
    let others: Vec<&String> = group.panels.iter().filter(|panel| *panel != moving).collect();
    let at = others.iter().filter(|panel| tabs.before(panel, x)).count();
    if stands_at == Some(at) {
        return None;
    }
    match at.checked_sub(1) {
        Some(last) => others.get(last).map(|onto| ((*onto).clone(), DockZone::After)),
        None => others.first().map(|onto| ((*onto).clone(), DockZone::Before)),
    }
}

/// What shows a drop beside `onto` or into its group: the part of the group it would fill, or a line between two tabs.
pub(crate) fn preview(groups: &[GroupPlace], tabs: &DockTabs, onto: &str, zone: DockZone) -> Option<Rect> {
    let group = groups.iter().find(|group| group.panels.iter().any(|p| p == onto))?;
    let whole = group.rect;
    let (half_w, half_h) = (whole.width / 2.0, whole.height / 2.0);
    Some(match zone {
        DockZone::Center => whole,
        DockZone::Before | DockZone::After => {
            let tab = tabs.get(onto)?;
            let at_left = (zone == DockZone::Before) == (tabs.direction == WritingDirection::Ltr);
            let middle = if at_left {
                tab.x - TAB_GAP / 2.0
            } else {
                tab.right() + TAB_GAP / 2.0
            };
            let last = (whole.right() - MARK).max(whole.x);
            Rect::new(
                (middle - MARK / 2.0).min(last).max(whole.x),
                tab.y,
                MARK,
                tabs.bar(group).height,
            )
        }
        DockZone::Left => Rect::new(whole.x, whole.y, half_w, whole.height),
        DockZone::Right => Rect::new(whole.x + half_w, whole.y, half_w, whole.height),
        DockZone::Top => Rect::new(whole.x, whole.y, whole.width, half_h),
        DockZone::Bottom => Rect::new(whole.x, whole.y + half_h, whole.width, half_h),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(rect: Rect, panels: &[&str]) -> GroupPlace {
        GroupPlace {
            path: String::new(),
            rect,
            panels: panels.iter().map(|&panel| panel.to_owned()).collect(),
            active: 0,
        }
    }

    fn landing(onto: &str, zone: DockZone) -> (String, DockZone) {
        (onto.to_owned(), zone)
    }

    #[test]
    fn a_tab_lands_between_the_two_whose_middles_are_around_it() {
        let groups = [
            group(Rect::new(0.0, 0.0, 400.0, 200.0), &["a", "b", "c"]),
            group(Rect::new(406.0, 0.0, 200.0, 200.0), &["d"]),
        ];
        let left = DockTabs::new(&groups, WritingDirection::Ltr, DOCK_TAB_HEIGHT, |_| 100.0, |_| 0.0);
        let at = |moving: &str, x: f32| drop_zone(&groups, &left, moving, x, 10.0);
        assert_eq!(at("a", 60.0), None, "its own place");
        assert_eq!(at("a", 140.0), None, "not past the middle of the next one");
        assert_eq!(at("a", 160.0), Some(landing("b", DockZone::After)));
        assert_eq!(at("a", 390.0), Some(landing("c", DockZone::After)));
        assert_eq!(at("c", 40.0), Some(landing("a", DockZone::Before)));
        assert_eq!(at("a", 420.0), Some(landing("d", DockZone::Before)));
        assert_eq!(at("d", 500.0), None, "alone in its group");
        assert_eq!(at("d", 403.0), None, "on the divider");

        let right = DockTabs::new(&groups, WritingDirection::Rtl, DOCK_TAB_HEIGHT, |_| 100.0, |_| 0.0);
        assert_eq!(right.get("a"), Some(Rect::new(300.0, 0.0, 100.0, DOCK_TAB_HEIGHT)));
        let at = |moving: &str, x: f32| drop_zone(&groups, &right, moving, x, 10.0);
        assert_eq!(at("a", 240.0), Some(landing("b", DockZone::After)));
        assert_eq!(at("c", 390.0), Some(landing("a", DockZone::Before)));
        let line = |tabs, zone| preview(&groups, tabs, "b", zone).map(|line| line.x + MARK / 2.0);
        assert_eq!(line(&left, DockZone::After), Some(203.0));
        assert_eq!(line(&right, DockZone::After), Some(197.0));
    }

    #[test]
    fn a_tab_that_ran_out_of_its_group_is_not_in_the_way_of_the_next_group() {
        let groups = [
            group(Rect::new(0.0, 0.0, 150.0, 200.0), &["a", "b"]),
            group(Rect::new(156.0, 0.0, 200.0, 200.0), &["c"]),
        ];
        let tabs = DockTabs::new(&groups, WritingDirection::Ltr, DOCK_TAB_HEIGHT, |_| 100.0, |_| 0.0);
        assert!(tabs.get("b").unwrap().contains(Point { x: 180.0, y: 10.0 }));
        assert_eq!(
            drop_zone(&groups, &tabs, "b", 180.0, 10.0),
            Some(landing("c", DockZone::Before))
        );
        let scrolled = DockTabs::new(&groups, WritingDirection::Ltr, DOCK_TAB_HEIGHT, |_| 100.0, |_| 900.0);
        assert_eq!(
            scrolled.get("b").map(Rect::right),
            Some(150.0),
            "no further than its end"
        );
    }

    #[test]
    fn sizes_that_are_no_numbers_do_not_panic() {
        for size in [f32::NAN, f32::INFINITY, -5.0, 0.0] {
            let groups = [group(Rect::new(0.0, 0.0, size, size), &["a", "b"])];
            let tabs = DockTabs::new(&groups, WritingDirection::Rtl, DOCK_TAB_HEIGHT, |_| 100.0, |_| 10.0);
            _ = drop_zone(&groups, &tabs, "a", 5.0, 5.0);
            _ = preview(&groups, &tabs, "b", DockZone::After);
        }
    }
}
