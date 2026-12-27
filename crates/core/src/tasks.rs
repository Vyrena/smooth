//! Which app buttons the bar shows, and matching windows to apps.
use crate::layout::{drop_index, move_item};

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back. `away`: does an app have windows that are only out of sight? Then
/// its place is kept, but it has no button.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String], away: impl Fn(&str) -> bool) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    let open = |id: &String| windows.iter().any(|w| w.1 == *id);
    order.retain(|id| (pins.contains(id) || open(id) || away(id)) && seen.insert(id.clone()));
    for p in pins {
        if !order.contains(p) {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let i = pins.iter().position(|x| x == p).unwrap_or(0);
            let at = pins[..i].iter().rev().find_map(|q| order.iter().position(|o| o == q)).map_or(0, |x| x + 1);
            order.insert(at, p.clone());
        }
    }
    // Older windows are at the back.
    for (_, id) in windows.iter().rev() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    order
        .iter()
        .filter(|id| !hidden.contains(id) && (pins.contains(id) || open(id)))
        .map(|id| Task { id: id.clone(), windows: windows.iter().filter(|w| w.1 == *id).map(|w| w.0).collect(), pinned: pins.contains(id) })
        .collect()
}

/// A button on the bar: an app with all its windows, or a single one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    /// Belongs to this button for as long as it is there, wherever it moves.
    pub key: String,
    /// The app.
    pub id: String,
    /// The window it stands for, if it stands for one alone.
    pub window: Option<isize>,
    /// What it stands for, front to back.
    pub windows: Vec<isize>,
    pub pinned: bool,
}
impl Button {
    /// Only what is open has a title to show.
    pub fn open(&self) -> bool {
        !self.windows.is_empty()
    }
}

/// One button for each app, however many windows it has.
pub fn combined(tasks: &[Task]) -> Vec<Button> {
    tasks.iter().map(|t| Button { key: t.id.clone(), id: t.id.clone(), window: None, windows: t.windows.clone(), pinned: t.pinned }).collect()
}

/// The arrangement of windows that have a button each. Windows lists them front to back, which changes
/// with every click, but a button has to stay where it is.
#[derive(Clone, Debug, Default)]
pub struct Seats {
    order: Vec<isize>,
    /// Every window and its app, in the order they came. The first one of an app goes by the name of the app alone. So
    /// the icon of a pinned app stays when it opens, and the first button stays when a second window comes.
    came: Vec<(isize, String)>,
}
impl Seats {
    /// `windows` are `(window, app id)`, front to back. New ones go to the end. `exists`: is a window that is not among
    /// them still there? One on another virtual desktop is, and finds its place when it comes back.
    pub fn update(&mut self, windows: &[(isize, String)], exists: impl Fn(isize) -> bool) {
        self.came.retain(|(h, _)| windows.iter().any(|w| w.0 == *h) || exists(*h));
        for (h, id) in windows.iter().rev() {
            match self.came.iter_mut().find(|c| c.0 == *h) {
                Some(c) if c.1 != *id => c.1.clone_from(id),
                Some(_) => {}
                None => self.came.push((*h, id.clone())),
            }
        }
        let came = &self.came;
        self.order.retain(|h| came.iter().any(|c| c.0 == *h));
        for (h, _) in came {
            if !self.order.contains(h) {
                self.order.push(*h);
            }
        }
    }
    /// Does an app have a window, in sight or not?
    pub fn has(&self, id: &str) -> bool {
        self.came.iter().any(|c| c.1 == id)
    }
    /// A button for each window, those of an app side by side. An app without one keeps its own.
    pub fn buttons(&self, tasks: &[Task]) -> Vec<Button> {
        let place = |h: &isize| self.order.iter().position(|o| o == h).unwrap_or(usize::MAX);
        let mut out = vec![];
        for t in tasks {
            if t.windows.is_empty() {
                out.extend(combined(std::slice::from_ref(t)));
                continue;
            }
            let first = self.came.iter().map(|c| c.0).find(|h| t.windows.contains(h));
            let mut windows = t.windows.clone();
            windows.sort_by_key(place);
            out.extend(windows.into_iter().map(|h| {
                let key = if first == Some(h) { t.id.clone() } else { format!("{}\t{h}", t.id) };
                Button { key, id: t.id.clone(), window: Some(h), windows: vec![h], pinned: t.pinned }
            }));
        }
        out
    }
    /// One window takes the place of another.
    pub fn shift(&mut self, window: isize, to: isize) {
        let place = |h| self.order.iter().position(|o| *o == h);
        if let (Some(a), Some(b)) = (place(window), place(to)) {
            move_item(&mut self.order, a, b);
        }
    }
}

/// Where a button that is dragged along the bar belongs.
#[derive(Clone, Debug, PartialEq)]
pub enum Shift {
    /// In the place of another window of the same app.
    Window(isize),
    /// The app, with all its windows, in the place of another one.
    App(String),
}

/// `row`: the buttons in order, with their centres. A neighbour gives way once the pointer passes its centre, an app
/// with several buttons once it passes the middle of them all.
pub fn shift(row: &[(&Button, f32)], from: usize, x: f32) -> Option<Shift> {
    let held = row.get(from)?.0;
    // Which buttons belong to one app: the first and the last.
    let mut apps: Vec<(usize, usize)> = vec![];
    for (i, (b, _)) in row.iter().enumerate() {
        match apps.last_mut() {
            Some((first, last)) if row[*first].0.id == b.id => *last = i,
            _ => apps.push((i, i)),
        }
    }
    let own = apps.iter().position(|(first, last)| (*first..=*last).contains(&from))?;
    let centres: Vec<f32> = apps.iter().map(|(first, last)| (row[*first].1 + row[*last].1) / 2.0).collect();
    let to = drop_index(&centres, own, x);
    if to != own {
        return Some(Shift::App(row[apps[to].0].0.id.clone()));
    }
    let (first, last) = apps[own];
    let centres: Vec<f32> = row[first..=last].iter().map(|r| r.1).collect();
    let to = &row[first + drop_index(&centres, from - first, x)].0;
    to.window.filter(|w| held.window != Some(*w)).map(Shift::Window)
}

/// Apps that had no window and have one now.
pub fn opened<'a>(before: &'a [Task], now: &'a [Task]) -> impl Iterator<Item = &'a Task> {
    now.iter().filter(|t| !t.windows.is_empty() && !before.iter().any(|b| b.id == t.id && !b.windows.is_empty()))
}

/// The window of an app to bring forward when one of its messages is clicked: the one in use, or else the
/// one that was used last. `windows` are front to back.
pub fn to_show(windows: &[isize], active: isize) -> Option<isize> {
    windows.iter().find(|w| **w == active).or(windows.first()).copied()
}

/// What is left of `tasks` for a screen that shows only its own windows. `pins`: whether pinned apps stay without one.
pub fn only(tasks: &[Task], pins: bool, here: impl Fn(isize) -> bool) -> Vec<Task> {
    let own = tasks.iter().map(|t| Task { id: t.id.clone(), windows: t.windows.iter().copied().filter(|w| here(*w)).collect(), pinned: t.pinned });
    own.filter(|t| !t.windows.is_empty() || pins && t.pinned).collect()
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == id).unwrap_or(pins.len()));
}

/// Whether a Start shortcut already lists a game found in a Steam library.
pub fn same_steam_game(id: &str, name: &str, game_id: &str, game_name: &str) -> bool {
    // The shortcut and the manifest can differ in punctuation or trailing spaces.
    if id.starts_with("steam://rungameid/") {
        id == game_id
    } else {
        name == game_name
    }
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER)) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let split = |p: &str| p.rfind('\\').map(|i| (p[..=i].to_lowercase(), p[i + 1..].to_lowercase()));
    let (dir, name) = split(exe)?;
    let same_name = apps.iter().position(|a| split(a.1).is_some_and(|(d, n)| (n == "update.exe" || n == name) && dir.starts_with(&d)));
    // Games are below the folder of Steam, but they are not Steam.
    if same_name.is_some() || dir.contains("\\steamapps\\") {
        return same_name;
    }
    // Programs that leave their windows to a helper further down: `…\Steam.exe` to `…\bin\steamwebhelper.exe`,
    // `…\Name.Launcher.exe` to `…\v1.2\Name.Client.exe`.
    apps.iter().position(|a| {
        split(a.1).is_some_and(|(d, n)| {
            let own = n.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
            own.len() > 2 && name.starts_with(own) && dir.len() > d.len() && dir.starts_with(&d)
        })
    })
}

/// Which task owns a media session? Each window supplies (task, app id, executable).
/// Some players publish only a file name. Two browser profiles can share that file.
pub fn media_owner<'a>(source: &str, windows: impl Iterator<Item = (&'a str, &'a str, &'a str)> + Clone) -> Option<&'a str> {
    if source.is_empty() {
        return None;
    }
    let same = |s: &str| source.eq_ignore_ascii_case(s);
    let mut exact = windows.clone().filter_map(|(task, app, _)| (same(app) || same(task)).then_some(task));
    if let Some(first) = exact.next() {
        return exact.all(|id| id == first).then_some(first);
    }
    let file = source.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"));
    let mut by_exe = windows.filter_map(|(task, _, exe)| (same(exe) || file && exe.rsplit('\\').next().is_some_and(same)).then_some(task));
    let first = by_exe.next()?;
    by_exe.all(|id| id == first).then_some(first)
}

/// Something pinned to the Windows taskbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub id: String,
    /// What it starts, if that is all it does. With arguments it can be anything the program does, such as a web
    /// page in a window of its own or one profile of a browser.
    pub program: String,
    /// The file of the shortcut.
    pub file: String,
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. If the program is in no list of apps, it
/// goes by its path, and if there is more to it than the program, by the shortcut. A pin that nobody recognises
/// stays as it is.
pub fn mend(pins: &[String], shortcuts: &[Shortcut], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in pins {
        let known = apps.iter().any(|a| a.0 == p);
        let shortcut = shortcuts.iter().find(|s| s.id == *p);
        let exe = if p.contains(":\\") { p } else { shortcut.map_or("", |s| &s.program) };
        let app = if known { None } else { match_app("", exe, apps) };
        let id = match app {
            Some(i) => apps[i].0,
            None if known || apps.is_empty() => p,
            None if exe.is_empty() => shortcut.map_or(p, |s| &s.file),
            None => exe,
        };
        let id = id.to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// A window that names itself like a shortcut on the taskbar belongs to that one: it is how the profiles of a browser
/// stay apart. Apps in the list keep their own names.
pub fn own_shortcut<'a>(aumid: &str, shortcuts: &'a [Shortcut], apps: &[(&str, &str)]) -> Option<&'a str> {
    let s = shortcuts.iter().find(|s| !aumid.is_empty() && s.id.eq_ignore_ascii_case(aumid))?;
    (s.program.is_empty() && !s.file.is_empty() && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(aumid))).then_some(&s.file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn steam_shortcuts_can_have_different_titles() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game(id, "Game", id, "Game "));
        assert!(same_steam_game(id, "Game Edition", id, "Game: Edition"));
    }
    #[test]
    fn steam_games_can_share_a_title() {
        assert!(!same_steam_game("steam://rungameid/10", "Game", "steam://rungameid/20", "Game"));
    }
    #[test]
    fn shortcuts_without_a_steam_id_still_match_by_name() {
        let id = "steam://rungameid/10";
        assert!(same_steam_game("Shortcut", "Game", id, "Game"));
        assert!(!same_steam_game("Shortcut", "Other", id, "Game"));
    }
    #[test]
    fn a_message_shows_the_window_in_use() {
        assert_eq!(to_show(&[], 7), None);
        assert_eq!(to_show(&[1, 2], 7), Some(1));
        // Already in front: that one stays, instead of the next one coming or it being put away.
        assert_eq!(to_show(&[1], 1), Some(1));
        assert_eq!(to_show(&[1, 2], 2), Some(2));
    }
    #[test]
    fn apps_that_were_opened() {
        let t = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: false };
        let before = [t("a", &[]), t("b", &[1]), t("c", &[2])];
        let now = [t("a", &[3]), t("b", &[1, 4]), t("c", &[]), t("d", &[5]), t("e", &[])];
        assert_eq!(opened(&before, &now).map(|t| t.id.as_str()).collect::<String>(), "ad");
        assert_eq!(opened(&now, &now).count(), 0);
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[], |_| false);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[], |_| false);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]), |_| false)), "aby");
    }
    #[test]
    fn a_screen_with_only_its_own_windows() {
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let all = arrange(&mut vec![], &s(&["a", "b"]), &w, &[], |_| false);
        let there = only(&all, false, |h| h == 3 || h == 4);
        assert_eq!(ids(&there), "xy");
        assert_eq!(there[0].windows, [4], "not the one on the other screen");
        let main = only(&all, true, |h| h == 1);
        assert_eq!((ids(&main).as_str(), main[1].windows.len()), ("abx", 0), "pins stay, without a mark");
    }
    fn keys(b: &[Button]) -> String {
        b.iter().map(|b| b.key.replace('\t', "")).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn every_window_has_a_button_that_stays() {
        let w = |list: &[(isize, &str)]| list.iter().map(|w| (w.0, w.1.to_string())).collect::<Vec<_>>();
        let (mut order, mut seats) = (vec![], Seats::default());
        let mut look = |seats: &mut Seats, list: &[(isize, &str)]| {
            seats.update(&w(list), |_| false);
            let tasks = arrange(&mut order, &s(&["a", "b"]), &w(list), &[], |_| false);
            (seats.buttons(&tasks), combined(&tasks))
        };
        let (each, whole) = look(&mut seats, &[(3, "x"), (2, "b"), (1, "x")]);
        assert_eq!((keys(&each).as_str(), keys(&whole).as_str()), ("a b x x3", "a b x"));
        assert_eq!(each.iter().map(|b| b.window).collect::<Vec<_>>(), [None, Some(2), Some(1), Some(3)]);
        assert!(!each[0].open() && each[0].pinned && each[2].windows == [1] && whole[2].windows == [3, 1]);
        // Another one comes to the front, and nothing moves.
        assert_eq!(look(&mut seats, &[(1, "x"), (3, "x"), (2, "b")]).0, each);
        // A pinned app that opens keeps its picture, and a new window goes to the end of its app.
        let (each, _) = look(&mut seats, &[(5, "x"), (4, "a"), (1, "x"), (3, "x"), (2, "b")]);
        assert_eq!(keys(&each), "a b x x3 x5");
        assert_eq!(each[0].window, Some(4));
        // When the one that goes by the name of the app closes, the next takes it over.
        let (each, _) = look(&mut seats, &[(5, "x"), (3, "x"), (2, "b")]);
        assert_eq!((keys(&each).as_str(), each[2].window), ("a b x x5", Some(3)));
        // Moved by hand, it holds, and so do the names.
        seats.shift(5, 3);
        assert_eq!(keys(&look(&mut seats, &[(3, "x"), (5, "x"), (2, "b")]).0), "a b x5 x");
    }
    #[test]
    fn places_are_kept_for_windows_that_are_out_of_sight() {
        let w = |list: &[(isize, &str)]| -> Vec<(isize, String)> { list.iter().map(|(h, id)| (*h, id.to_string())).collect() };
        let (mut order, mut seats) = (vec![], Seats::default());
        // The windows that exist; what is listed is on this desktop.
        let mut look = |list: &[(isize, &str)], all: &[isize]| {
            seats.update(&w(list), |h| all.contains(&h));
            let tasks = arrange(&mut order, &["p".to_string()], &w(list), &[], |id| seats.has(id));
            seats.buttons(&tasks).into_iter().map(|b| (b.key, b.window)).collect::<Vec<_>>()
        };
        let here = [(4, "y"), (3, "x"), (2, "x"), (1, "x")];
        let before = look(&here, &[1, 2, 3, 4]);
        assert_eq!(before.iter().map(|b| b.1).collect::<Vec<_>>(), [None, Some(1), Some(2), Some(3), Some(4)]);
        // Another desktop, where `y` is not and `x` has a window more.
        let there = look(&[(5, "x"), (6, "z")], &[1, 2, 3, 4, 5, 6]);
        assert_eq!(there, [("p".to_string(), None), ("x".to_string(), Some(5)), ("z".to_string(), Some(6))]);
        // Back, with another window in front.
        assert_eq!(look(&[(1, "x"), (4, "y"), (3, "x"), (2, "x")], &[1, 2, 3, 4, 5, 6]), before);
        // What closes in the meantime is forgotten.
        look(&[], &[2]);
        assert_eq!(look(&here, &[1, 2, 3, 4]).iter().map(|b| b.1).collect::<Vec<_>>(), [None, Some(2), Some(1), Some(3), Some(4)]);
    }
    #[test]
    fn a_dragged_button_moves_within_its_app_and_then_with_it() {
        let b = |id: &str, h: isize| Button { key: format!("{id}{h}"), id: id.into(), window: (h > 0).then_some(h), ..Default::default() };
        // Centres at 10, 30, 50, 70, 90: a pin, three windows of one app and one of another.
        let all = [b("p", 0), b("x", 1), b("x", 2), b("x", 3), b("y", 4)];
        let row: Vec<(&Button, f32)> = all.iter().enumerate().map(|(i, b)| (b, 10.0 + 20.0 * i as f32)).collect();
        assert_eq!(shift(&row, 1, 45.0), None, "not yet");
        assert_eq!(shift(&row, 1, 51.0), Some(Shift::Window(2)));
        assert_eq!(shift(&row, 1, 75.0), Some(Shift::Window(3)));
        assert_eq!(shift(&row, 1, 91.0), Some(Shift::App("y".into())), "past the next app, all of them go");
        assert_eq!(shift(&row, 3, 9.0), Some(Shift::App("p".into())));
        // Into an app with several windows: once past the middle of them.
        assert_eq!(shift(&row, 4, 60.0), None);
        assert_eq!(shift(&row, 4, 49.0), Some(Shift::App("x".into())));
        assert_eq!(shift(&row, 0, 51.0), Some(Shift::App("x".into())));
        assert_eq!(shift(&row, 9, 51.0), None);
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| Shortcut { id: id.into(), program: exe.into(), file: format!(r"C:\Pins\{id}.lnk") });
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn profiles_of_a_browser_stay_apart() {
        let apps = [("Browser", r"C:\B\browser.exe")];
        let own = |n: u8| Shortcut { id: format!("Browser.UserData.Profile{n}"), program: String::new(), file: format!(r"C:\Pins\{n}\Browser.lnk") };
        let shortcuts = [own(1), own(2), Shortcut { id: "Browser".into(), program: String::new(), file: r"C:\Pins\Browser.lnk".into() }];
        let pins = s(&["Browser.UserData.Profile1", "Browser", "Browser.UserData.Profile2"]);
        assert_eq!(mend(&pins, &shortcuts, &apps), s(&[r"C:\Pins\1\Browser.lnk", "Browser", r"C:\Pins\2\Browser.lnk"]));
        assert_eq!(own_shortcut("Browser.UserData.Profile2", &shortcuts, &apps), Some(r"C:\Pins\2\Browser.lnk"));
        assert_eq!(own_shortcut("Browser", &shortcuts, &apps), None, "an app of its own");
        assert_eq!(own_shortcut("", &shortcuts, &apps), None);
        assert_eq!(own_shortcut("Browser.UserData.Profile3", &shortcuts, &apps), None);
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[], |_| false);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[], |_| false)), "abcx");
    }
    #[test]
    fn media_owner_needs_one_task_even_with_several_windows() {
        let work = ("work.lnk", "Browser.Work", r"C:\Apps\Browser.exe");
        let home = ("home.lnk", "Browser.Home", work.2);
        let windows = [work, home, work];
        assert_eq!(media_owner("browser.WORK", windows.into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("browser.exe", windows.into_iter()), None);
        assert_eq!(media_owner(work.2, windows.into_iter()), None);
        assert_eq!(media_owner("BROWSER.exe", [work, work].into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("", [("task", "", "")].into_iter()), None);
    }

    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }
}
