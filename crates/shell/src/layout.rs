//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, fit_titles, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps` and `ctx.title`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    ctx.words = bar::WORDS.1;
    let had = ctx.title > 0.0;
    let order = &st.cfg.bar.order;
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let buttons = st.buttons_on(ctx.monitor);
    let n = buttons.len();
    // Start, and the two ends.
    let least = 10.0 + bar::SLOT;
    let mut left_out = false;
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let room = ctx.w - MARGIN * 2.0 - others;
        ctx.apps = fit_apps(n, bar::SLOT, least, room);
        if ctx.apps >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
        left_out = true;
    }
    // Titles get only what is left after that, and never at the cost of an island.
    let close = bar::close(st);
    let titles = |apps: usize, room: f32, least_title: f32| {
        let open = buttons[..apps].iter().filter(|b| b.open()).count();
        let slots = apps + (apps < n) as usize;
        if st.cfg.bar.titles {
            fit_titles(slots, open, bar::SLOT, least, room, (close + least_title, bar::SLOT + bar::TITLE.1))
        } else {
            0.0
        }
    };
    // The pill says something else every few minutes. On a full bar the titles would change with it, so they leave room for the usual,
    // and only step back for what is wider.
    let (pill, others) = items.iter().filter(|i| i.kind != Island::Apps).fold((0.0, 0.0), |(p, o), i| if i.kind == Island::Pill { (i.w, o + GAP) } else { (p, o + i.w + GAP) });
    // A unit less, or a rounding error could cost the button in the corner its place.
    let room = ctx.w - MARGIN * 2.0 - others - 1.0;
    ctx.title = titles(ctx.apps, room - bar::PILL_ROOM, if had { bar::TITLE_STAY } else { bar::TITLE_LEAST });
    if (left_out || ctx.apps < n) && !had && pill > bar::PILL_ROOM {
        // An island or a few buttons have left for a notification. Their room is not for titles that would go again in a moment.
        ctx.title = 0.0;
    }
    if ctx.title > 0.0 && pill > bar::PILL_ROOM {
        ctx.title = titles(ctx.apps, room - pill, bar::TITLE_TIGHT);
        if ctx.title == 0.0 && matches!(st.pill(), crate::state::Pill::Toast) {
            // Rather a few words less of a notification than all titles gone and back again.
            let short = |words: f32| bar::size(st, sh, Ctx { words, ..*ctx }, Island::Pill).0;
            let spare = (room - short(bar::WORDS.0)).floor();
            if titles(ctx.apps, spare, bar::TITLE_TIGHT) > 0.0 {
                // What is left when each title is as narrow as it may be goes to the words.
                let open = buttons[..ctx.apps].iter().filter(|b| b.open()).count() as f32;
                let bare = (ctx.apps + (ctx.apps < n) as usize) as f32 - open;
                ctx.words = bar::WORDS.0 + (spare - least - bare * bar::SLOT - open * (close + bar::TITLE_TIGHT)).floor().clamp(0.0, bar::WORDS.1 - bar::WORDS.0);
                let pill = short(ctx.words);
                ctx.title = titles(ctx.apps, room - pill, bar::TITLE_TIGHT);
                for i in items.iter_mut().filter(|i| i.kind == Island::Pill) {
                    i.w = pill;
                }
            }
        }
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // At the end of the row, the button for the desktop goes to the corner, where Windows has its own. The rest stays in the middle.
    let corner = items.pop_if(|i| i.kind == Island::ShowDesktop).map(|i| Placed { kind: i.kind, x: (ctx.w - MARGIN - i.w).floor(), w: i.w });
    // A row too long for that steps aside for it.
    let mut placed = row(&items, ctx.w, GAP);
    let corner = corner.filter(|c| {
        let over = placed.last().map_or(0.0, |p| p.x + p.w + GAP - c.x).max(0.0);
        let room = placed.first().is_none_or(|p| p.x - over >= MARGIN);
        if room {
            placed.iter_mut().for_each(|p| p.x -= over);
        } else {
            items.push(Item { kind: c.kind, w: c.w });
            placed = row(&items, ctx.w, GAP);
        }
        room
    });
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match at.cmp(&mid) {
            Ordering::Less => 1.0,
            Ordering::Equal => 0.5,
            Ordering::Greater => 0.0,
        };
        let mut next = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
        let find = |v: &[Placed<Island>], i: Island| v.iter().position(|p| p.kind == i);
        if let (Some(me), Some(apps), Some(panel)) = (find(&placed, i), find(&placed, Island::Apps), find(&next, i).map(|k| next[k])) {
            // How much there is next to the panel, and who has to share it.
            let (side, room) = if apps < me { (&placed[..me], panel.x - MARGIN) } else { (&placed[me + 1..], corner.map_or(ctx.w - MARGIN, |c| c.x - GAP) - panel.x - panel.w) };
            let wanted: f32 = side.iter().map(|p| p.w + GAP).sum();
            let own = placed[apps].w;
            // A unit less, or a rounding error could cost somebody the place.
            let left = own - (wanted - room) - 1.0;
            if ctx.title > 0.0 && left < own - 1.0 {
                ctx.title = titles(ctx.apps, left, bar::TITLE_TIGHT);
                placed[apps].w = bar::size(st, sh, *ctx, Island::Apps).0;
                next = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
            }
            if apps != me && find(&next, Island::Apps).is_none() {
                // Even the icons are too many. Those that do not fit are under "more", and Start stays where it can be found.
                let between: f32 = if apps < me { &placed[apps + 1..me] } else { &placed[me + 1..apps] }.iter().map(|p| p.w + GAP).sum();
                let edge = if apps < me { room } else { ctx.w - MARGIN - panel.x - panel.w };
                let room = edge - between - GAP - 1.0;
                if room >= least + 2.0 * bar::SLOT {
                    ctx.apps = fit_apps(n, bar::SLOT, least, room);
                    placed[apps].w = bar::size(st, sh, *ctx, Island::Apps).0;
                    next = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
                }
            }
        }
        placed = next;
    }
    // Like everything next to a panel, it leaves when there is no room for both.
    placed.extend(corner.filter(|c| placed.last().is_none_or(|p| p.x + p.w + GAP <= c.x)));
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// Keep the whole row clear, even when a notification makes the pill taller.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let gap = if st.cfg.bar.magnify { 16.0 } else { 10.0 };
    let inset = MARGIN + bar::pill_height(st) + gap;
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, title: 0.0, words: crate::views::bar::WORDS.1, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    /// A pin that is closed, and `n` windows of three apps.
    fn open(st: &mut State, n: isize) {
        let mut windows: Vec<(isize, String)> = (1..=n).map(|h| (h, format!("app{}", h % 3))).collect();
        windows.reverse();
        st.seats.update(&windows, |_| false);
        st.tasks = smooth_core::tasks::arrange(&mut vec![], &["pin".into()], &windows, &[], |_| false);
    }
    const FEW: [Island; 4] = [Island::Status, Island::Pill, Island::Apps, Island::Ai];
    fn apps(v: &[(Island, Rect)]) -> Rect {
        v.iter().find(|i| i.0 == Island::Apps).expect("the apps are there").1
    }
    #[test]
    fn titles_only_take_what_is_left() {
        let sh = shared();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            for order in [smooth_core::config::Bar::default().order, FEW.to_vec()] {
                for n in 0..=16 {
                    let (mut ctx, mut st) = screen(w, 900.0);
                    st.cfg.bar.order = order.clone();
                    open(&mut st, n);
                    st.cfg.bar.titles = false;
                    let without = islands(&st, &sh, &mut ctx, None);
                    let shown = ctx.apps;
                    assert_eq!(ctx.title, 0.0);
                    st.cfg.bar.titles = true;
                    let with = islands(&st, &sh, &mut ctx, None);
                    assert_eq!(ctx.apps, shown, "no button gives way to a title");
                    let kinds = |v: &[(Island, Rect)]| v.iter().map(|i| i.0).collect::<Vec<_>>();
                    assert_eq!(kinds(&without), kinds(&with), "{n} windows on {w}");
                    let (slot, title) = bar::shares(&st, ctx.title);
                    assert!(ctx.title == 0.0 || (bar::TITLE_LEAST..=bar::TITLE.1).contains(&title));
                    assert!(ctx.title == 0.0 || slot == bar::SLOT || title <= bar::TITLE.0, "the icons keep their space while the titles have theirs");
                    let open = st.buttons_on(0)[..ctx.apps].iter().filter(|b| b.open()).count();
                    let wider = if ctx.title > 0.0 { ctx.title - bar::SLOT } else { 0.0 };
                    assert_eq!(apps(&with).w, apps(&without).w + open as f32 * wider);
                    if ctx.title > 0.0 {
                        assert!(with[0].1.x >= MARGIN && with[with.len() - 1].1.right() <= w - MARGIN, "{with:?}");
                    }
                }
            }
        }
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.order = FEW.to_vec();
        open(&mut st, 4);
        islands(&st, &sh, &mut ctx, None);
        assert_eq!(ctx.title, bar::SLOT + bar::TITLE.1);
        open(&mut st, 30);
        islands(&st, &sh, &mut ctx, None);
        assert_eq!(ctx.title, 0.0, "icons alone, and the rest under \"more\"");
    }
    #[test]
    fn titles_use_all_the_room_there_is_before_they_go() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.order = vec![Island::Pill, Island::Apps, Island::Tray, Island::Status, Island::ShowDesktop];
        for i in 0..6 {
            let mut icon = smooth_platform::tray::Icon::default();
            icon.pin_key = format!("app:chat:{i}");
            icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
            st.cfg.bar.toggle_tray_pin(&icon.pin_key);
            st.tray.push(icon);
        }
        let mut last = f32::MAX;
        for n in 1..=14 {
            open(&mut st, n);
            // The pin that is closed would be one more button.
            st.tasks.retain(|t| !t.windows.is_empty());
            let v = islands(&st, &sh, &mut ctx, None);
            let (slot, title) = bar::shares(&st, ctx.title);
            assert!(title >= bar::TITLE_LEAST && ctx.title <= last, "{n} windows: {title}");
            assert!(title >= bar::TITLE.0 || slot == bar::close(&st), "the space around the icons goes first");
            assert_eq!(v.iter().map(|i| i.0).collect::<Vec<_>>(), st.cfg.bar.order);
            assert!(v[0].1.x >= MARGIN && v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x), "{n} windows: {v:?}");
            last = ctx.title;
        }
    }
    #[test]
    fn titles_leave_the_button_for_the_desktop_in_its_corner() {
        let sh = shared();
        for n in 1..=12 {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.order = FEW.into_iter().chain([Island::ShowDesktop]).collect();
            open(&mut st, n);
            let v = islands(&st, &sh, &mut ctx, None);
            let r = v.last().unwrap();
            assert_eq!(r.0, Island::ShowDesktop);
            assert!(r.1.right() > ctx.w - MARGIN - 1.0 && v[v.len() - 2].1.right() + GAP <= r.1.x, "{n} windows: {v:?}");
        }
    }
    #[test]
    fn titles_step_back_for_a_panel() {
        let sh = shared();
        let mut shrunk = 0;
        for w in [1920.0, 1366.0] {
            // On either side of the pill.
            for order in [FEW.to_vec(), vec![Island::Pill, Island::Apps, Island::Ai, Island::Status, Island::ShowDesktop], vec![Island::Apps, Island::Pill, Island::Status]] {
                for n in 6..=12 {
                    let (mut ctx, mut st) = screen(w, 900.0);
                    st.cfg.bar.order = order.clone();
                    open(&mut st, n);
                    islands(&st, &sh, &mut ctx, None);
                    let rest = ctx;
                    for (i, s) in [(Island::Pill, (456.0, 700.0)), (Island::Status, (384.0, 500.0))] {
                        let v = islands(&st, &sh, &mut ctx, Some((i, s)));
                        let r = apps(&v);
                        assert!(ctx.title <= rest.title);
                        assert!(ctx.title == 0.0 || bar::shares(&st, ctx.title).1 >= bar::TITLE_TIGHT);
                        assert!(ctx.title == 0.0 || ctx.apps == rest.apps, "titles go before buttons do");
                        assert_eq!(r.w, bar::size(&st, &sh, ctx, Island::Apps).0);
                        shrunk += (ctx.title < rest.title) as usize;
                        for (k, r) in &v {
                            assert!(r.x >= MARGIN && r.right() <= w - MARGIN, "{k:?} {r:?} with {n} windows on {w}");
                        }
                        assert!(v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x + 1e-3), "{v:?}");
                        // The panel is where it would be if the titles kept their width: only the others move.
                        let panel = v.iter().find(|x| x.0 == i).unwrap().1;
                        let before = islands(&st, &sh, &mut ctx, None).iter().find(|x| x.0 == i).unwrap().1;
                        assert_eq!((ctx.apps, ctx.title), (rest.apps, rest.title), "and all is as it was");
                        let at = |k| order.iter().position(|o| *o == k).unwrap();
                        let hold = match at(i).cmp(&at(Island::Pill)) {
                            Ordering::Less => 1.0,
                            Ordering::Equal => 0.5,
                            Ordering::Greater => 0.0,
                        };
                        let x = (before.x + (before.w - s.0) * hold).round().clamp(MARGIN, w - MARGIN - s.0);
                        assert_eq!(panel.x, x);
                    }
                }
            }
        }
        assert!(shrunk > 0);
    }
    #[test]
    fn titles_do_not_come_and_go_with_what_the_pill_says() {
        use smooth_platform::notify::Note;
        let sh = shared();
        let (mut shown, mut lost) = (0, vec![]);
        let orders = [smooth_core::config::Bar::default().order, FEW.to_vec(), vec![Island::Pill, Island::Apps, Island::Ai, Island::Status]];
        for (w, order, n) in [1920.0, 1536.0, 1366.0, 1280.0, 2048.0, 1707.0].into_iter().flat_map(|w| orders.iter().flat_map(move |o| (1..=16).map(move |n| (w, o, n)))) {
            let (mut ctx, mut st) = screen(w, 1080.0);
            st.cfg.bar.order.clone_from(order);
            open(&mut st, n);
            islands(&st, &sh, &mut ctx, None);
            let (quiet, until) = (ctx.title, std::time::Instant::now() + std::time::Duration::from_secs(60));
            st.volume_until = Some(until);
            islands(&st, &sh, &mut ctx, None);
            assert_eq!(ctx.title, quiet);
            st.volume_until = None;
            let words = "A long message that takes all the room the pill can give it, and a little more";
            let note = Note { id: 1, app: "Chat".into(), aumid: String::new(), title: words.into(), body: words.into(), at: 0, face: None, link: None };
            st.toast = Some(crate::state::Toast { note, until, to: crate::state::To::Sender });
            let v = islands(&st, &sh, &mut ctx, None);
            shown += (quiet > 0.0) as usize;
            if quiet > 0.0 && ctx.title == 0.0 {
                lost.push((w, n));
            }
            assert!(quiet > 0.0 || ctx.title == 0.0);
            assert!(v[0].1.x >= MARGIN && v[v.len() - 1].1.right() <= ctx.w - MARGIN);
            // The pill is as wide as what is in it.
            let pill = v.iter().find(|i| i.0 == Island::Pill).unwrap().1;
            assert_eq!(pill.w, bar::size(&st, &sh, ctx, Island::Pill).0);
        }
        // Only where there is next to no room for the titles to begin with.
        assert!(shown > 60 && lost.iter().all(|l| l.1 <= 2), "{shown} {lost:?}");
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.last().unwrap().1.right() - before[0].1.x + 2.0 * MARGIN + GAP + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // One that may stand apart from the row has a test of its own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| *i != Island::ShowDesktop).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
