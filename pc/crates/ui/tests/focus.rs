//! Key presses sent through the window, as a keyboard would, with no window on screen:
//! the focus engine (move() in big-screen.js) on each screen, the sign-in field rules,
//! the profile menu, Back, and the player's own keys.
//!
//! Slint keeps one platform per thread, so this is one test that walks through the app.

use iptviewer_ui::focus::act_of;
use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::{Api, Events, Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use std::cell::RefCell;
use std::rc::Rc;

struct T {
    stage: Stage,
    app: Screens,
}

impl T {
    fn press(&self, key: Key) {
        self.stage.key(&k(key));
    }
    fn press_n(&self, key: Key, n: usize) {
        for _ in 0..n {
            self.press(key);
        }
    }
    fn focus(&self) -> String {
        self.app.focused()
    }
    fn act(&self, a: &str) {
        self.app.act(a);
        self.stage.settle();
    }
    fn vm(&self) -> Vm<'_> {
        self.app.window().global::<Vm>()
    }
}

#[test]
fn walk_through_the_screens() {
    let stage = Stage::install(960, 540);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    let t = T { stage, app };

    home(&t);
    live(&t);
    library_filters(&t);
    detail(&t);
    search(&t);
    menu_and_settings(&t);
    // the account screen (2026-12-19)
    account_screen(&t);
    player(&t);
    esc_in_full_screen(&t);
    detail_back(&t);
    offline_bar(&t);
    click_outside(&t);
    providers_and_settings(&t);
    window_buttons(&t);
    paste_and_menu(&t);
    sign_in(&t);
}

fn home(t: &T) {
    t.app.with(|c| c.focus_default());
    t.stage.settle();
    let f = t.focus();
    assert!(f.starts_with("home/play:") && f.ends_with("#hero"), "Home starts on the hero's Play, got {f}");
    t.press(Key::RightArrow);
    assert!(act_of(&t.focus()).starts_with("detail:"), "Right goes to More info");
    t.press(Key::RightArrow);
    assert!(act_of(&t.focus()).starts_with("mylist:"), "then Add to my list");
    // the banner turns through the five newest movies: Right on Add to my list shows the
    // next, Left on Play the one before (round from the first to the last); the focus stays
    // on the same button, now for the movie shown
    let hero = || t.vm().get_hero();
    assert_eq!((hero().count, hero().index), (5, 0));
    let first = hero().title.to_string();
    t.press(Key::RightArrow);
    assert_eq!(hero().index, 1);
    assert_ne!(hero().title.to_string(), first);
    assert_eq!(t.focus(), hero().list_fid.to_string(), "still on Add to my list, for the new movie");
    t.press_n(Key::LeftArrow, 2);
    assert_eq!(t.focus(), hero().play_fid.to_string(), "Left walks back to Play first");
    assert_eq!(hero().index, 1, "without turning");
    t.press(Key::LeftArrow);
    assert_eq!((hero().index, hero().title.to_string()), (0, first.clone()));
    assert_eq!(t.focus(), hero().play_fid.to_string());
    t.press(Key::LeftArrow);
    assert_eq!(hero().index, 4, "round to the last");
    t.press(Key::RightArrow);
    assert!(act_of(&t.focus()).starts_with("detail:") && hero().index == 4, "Right from Play is More info");
    t.press_n(Key::RightArrow, 2);
    assert_eq!(hero().index, 0, "round to the first");
    // the timer turns it every 8 seconds, but never while the banner is highlighted
    t.stage.wait(8100);
    assert_eq!(hero().index, 0, "not while highlighted");
    t.press(Key::DownArrow);
    assert!(!t.focus().ends_with("#hero"));
    t.stage.wait(8100);
    assert_eq!(hero().index, 1, "turned with the focus on a row");
    t.press(Key::UpArrow);
    assert!(t.focus().ends_with("#hero"), "back on the banner, got {}", t.focus());
    t.press(Key::UpArrow);
    assert!(t.focus().starts_with("top/"), "Up from the hero goes to the top bar, got {}", t.focus());
    t.press(Key::DownArrow);
    assert!(t.focus().starts_with("home/"), "and Down comes back");

    // Down three times scrolls Home and the top bar turns solid
    t.act("go:live");
    t.act("go:home");
    t.press_n(Key::DownArrow, 3);
    assert!(t.focus().contains("#r"), "three rows down is a poster row, got {}", t.focus());
    assert!(t.vm().get_top_solid(), "the top bar is solid once Home has scrolled");
    // Back on Home does nothing harmful and Up goes all the way back to the hero
    t.press_n(Key::UpArrow, 3);
    assert!(t.focus().ends_with("#hero"), "back up to the hero, got {}", t.focus());
    assert!(!t.vm().get_top_solid(), "the hero scrolls Home back to the top");

    // Home's order: Continue watching, the four recently added rows, then My list once the
    // hero button adds to it; no "On now" row (the provider sends no guide)
    let titles = || t.vm().get_rows().iter().map(|r| r.title.to_string()).collect::<Vec<_>>();
    let before = titles();
    assert_eq!(
        before[..5],
        ["Continue watching", "Recently added Arabic movies", "Recently added English movies", "Recently added Arabic series", "Recently added English series"],
        "{before:?}"
    );
    assert!(!before.iter().any(|r| r.starts_with("On now")), "{before:?}");
    t.press(Key::RightArrow);
    t.press(Key::RightArrow);
    t.press(Key::Return);
    assert_eq!(t.vm().get_hero().list_label, "In my list");
    assert_eq!(titles()[5], "My list", "My list comes after the recently added rows");
    // then the suggestions: from what was watched, an actor's row, the season, Top rated
    let after = titles()[6..].to_vec();
    assert!(after[0].starts_with("Because you watched "), "{after:?}");
    assert!(after.contains(&"Ramadan 2026".to_string()) && after.last().unwrap() == "Top rated", "{after:?}");
    assert!(act_of(&t.focus()).starts_with("mylist:"), "focus stays on the button");
    t.press(Key::Return);
    assert_eq!(t.vm().get_hero().list_label, "Add to my list");

    // a wrestling show, however new, stays out of the recently added movie rows
    t.app.with(|c| {
        let gi = iptviewer_ui::sample::FACETS.iter().position(|f| *f == "Genre").unwrap();
        let mut m = c.cat.movies[1].clone();
        m.id = format!("m{}", c.cat.movies.len());
        m.title = "Made Up Wrestling Night".into();
        m.added += 1;
        m.t.0[gi] = vec!["Wrestling".into()];
        c.cat.movies.push(m);
    });
    t.act("go:live");
    t.act("go:home");
    let titles_in = |row: &str| -> Vec<String> {
        let rows = t.vm().get_rows();
        let r = rows.iter().find(|r| r.title == row).unwrap();
        r.posters.iter().map(|p| p.title.to_string()).collect()
    };
    assert!(!titles_in("Recently added English movies").contains(&"Made Up Wrestling Night".to_string()));
    // nor in the banner: turn through all of it with its dots
    for i in 0..t.vm().get_hero().count {
        t.app.with(|c| c.handle(iptviewer_ui::controller::Ev::Page("home/hero-dot".into(), i)));
        assert_ne!(t.vm().get_hero().title, "Made Up Wrestling Night");
    }
    t.app.with(|c| c.handle(iptviewer_ui::controller::Ev::Page("home/hero-dot".into(), 0)));
    t.app.with(|c| {
        c.cat.movies.pop();
    });
    t.act("go:live");
    t.act("go:home");

    // a provider that sends no dates: the rows keep to its "Recently added" category
    let english = || t.vm().get_rows().iter().find(|r| r.title == "Recently added English movies").map(|r| r.posters.row_count());
    assert_eq!(english(), Some(18), "dated: every English movie but the banner's");
    t.app.with(|c| c.cat.movies.iter_mut().chain(c.cat.series.iter_mut()).for_each(|m| m.added = 0));
    t.act("go:live");
    t.act("go:home");
    assert_eq!(english(), Some(6), "undated: the six recently added ones besides the banner's");
    assert_eq!(t.vm().get_hero().title, "Glass Harbour");
}

fn live(t: &T) {
    t.act("go:live");
    let first = t.focus();
    assert!(first.starts_with("live/play:"), "Live TV starts on the first channel, got {first}");
    t.press(Key::DownArrow);
    let second = t.focus();
    assert_ne!(first, second);
    assert_eq!(t.vm().get_preview().name.as_str(), t.vm().get_live_rows().row_data(1).unwrap().name.as_str(), "the preview follows the focus");
    // Right reaches the star; Enter takes the channel out of the favourites
    t.press(Key::RightArrow);
    assert!(act_of(&t.focus()).starts_with("fav:"), "Right goes to the star, got {}", t.focus());
    let id = act_of(&t.focus())[4..].to_string();
    let seen = Rc::new(RefCell::new(None));
    let s2 = seen.clone();
    t.app.window().global::<Events>().on_favourite_toggled(move |id, on| *s2.borrow_mut() = Some((id.to_string(), on)));
    t.press(Key::Return);
    assert_eq!(seen.borrow().clone(), Some((id.clone(), false)));
    assert_eq!(t.app.with(|c| c.toast.clone()), "Removed from favourites");
    // in Favourites the row goes away, so the focus falls back to the first channel
    assert!(!t.vm().get_live_rows().iter().any(|r| r.fav_fid.ends_with(&id)));
    assert!(act_of(&t.focus()).starts_with("play:"), "focus falls back to a channel, got {}", t.focus());
    t.act(&format!("fav:{id}")); // and back in
    assert_eq!(seen.borrow().clone(), Some((id, true)));
    t.press(Key::RightArrow);
    t.press(Key::LeftArrow);
    assert!(act_of(&t.focus()).starts_with("play:"), "Left goes back to the channel");
    live_quality(t);
    // Left again reaches the category list
    t.press(Key::LeftArrow);
    assert!(act_of(&t.focus()).starts_with("lcat:"), "then the categories, got {}", t.focus());
    // the filter panel: opens on the chosen value, Back returns to the filter
    t.act("fopen:live:Country");
    assert_eq!(t.focus(), "fpanel/fset:");
    t.press(Key::DownArrow);
    assert!(t.focus().starts_with("fpanel/fset:"));
    t.press(Key::Escape);
    assert_eq!(t.focus(), "live/fopen:live:Country");
    assert!(!t.vm().get_fpanel_show());
}

/// The preview's quality buttons (PC, 2026-12-18): from a channel row, Right past the star
/// reaches the picture and Down the buttons, without changing the channel shown; OK opens
/// the player in the highlighted quality; Back returns to the channel's row.
fn live_quality(t: &T) {
    let row = t.focus();
    let id = act_of(&row)[5..].to_string();
    let shown = t.vm().get_preview().name.to_string();
    t.press_n(Key::RightArrow, 2);
    assert_eq!(act_of(&t.focus()), format!("pv:{id}"), "Right past the star reaches the picture");
    t.press(Key::DownArrow);
    let quals: Vec<_> = t.vm().get_preview().quals.iter().collect();
    assert!(!quals.is_empty() && quals[0].first, "the first quality is the Default one");
    assert_eq!(t.focus(), quals[0].fid.as_str(), "Down reaches the first quality");
    if quals.len() > 1 {
        t.press(Key::RightArrow);
    }
    let i = if quals.len() > 1 { 1 } else { 0 };
    assert_eq!(t.focus(), quals[i].fid.as_str());
    assert_eq!(t.vm().get_preview().name.as_str(), shown, "the panel keeps its channel");
    let label = quals[i].label.to_string();
    assert_eq!(t.vm().get_preview().hint.to_string(), format!("OK to watch in {label} · Back to return"));
    t.press(Key::Return);
    assert_eq!(t.app.with(|c| c.p.as_ref().map(|p| (p.id.clone(), p.quality.clone()))), Some((id, Some(label))), "the player opens in that quality");
    t.press(Key::Escape);
    assert_eq!(t.focus(), quals[i].fid.as_str(), "closing the player returns to the quality");
    t.press(Key::Escape);
    assert_eq!(t.focus(), row, "Back returns to the channel's row");
}

fn library_filters(t: &T) {
    t.act("go:movies");
    assert_eq!(t.focus(), "lib/fopen:movies:Language", "Movies starts on the first filter");
    t.press(Key::Return);
    t.stage.wait(300);
    assert_eq!(t.focus(), "lib/fset:", "the value row opens on All");
    assert!(t.vm().get_lib_values_show());
    t.press_n(Key::RightArrow, 2);
    let v = act_of(&t.focus())[5..].to_string();
    t.press(Key::Return);
    assert_eq!(t.focus(), "lib/fopen:movies:Language", "choosing a value returns to its filter");
    assert_eq!(t.vm().get_lib_filters().row_data(0).unwrap().label.to_string(), format!("Language: {v}"));
    assert!(t.vm().get_lib_small().ends_with("of 32"));
    // Down into the grid, then Back goes to Home
    t.press(Key::DownArrow);
    assert!(t.focus().starts_with("lib/detail:"), "Down reaches the posters, got {}", t.focus());
    t.act("fclear:movies");
    assert_eq!(t.vm().get_lib_small(), "32 of 32");
}

fn detail(t: &T) {
    t.act("go:series");
    t.press(Key::DownArrow);
    let poster = t.focus();
    t.press(Key::Return);
    assert!(t.focus().starts_with("detail/play:"), "a series opens on its Play button");
    t.press(Key::Escape);
    assert_eq!(t.focus(), poster, "Back returns to the poster that was opened");
}

fn search(t: &T) {
    t.act("go:search");
    assert_eq!(t.focus(), "search/key:a");
    t.stage.type_text("nile");
    assert_eq!(t.vm().get_query(), "nile");
    assert!(t.vm().get_results().iter().any(|r| r.kind == 0 && r.title == "Channels"));
    t.press(Key::Backspace);
    assert_eq!(t.vm().get_query(), "nil");
    t.press(Key::Return); // the focused key "a"
    assert_eq!(t.vm().get_query(), "nila");
    // Ctrl+V pastes the first line of the clipboard into the query
    t.act("key:clear");
    *t.stage.clipboard.borrow_mut() = "nile\nsecond line".into();
    t.stage.ctrl_key("v");
    assert_eq!(t.vm().get_query(), "nile");
    // Backspace held down clears the text and stays in Search
    t.act("key:clear");
    t.stage.type_text("nile");
    t.stage.hold_key(&k(Key::Backspace), 10);
    assert_eq!(t.vm().get_query(), "");
    assert!(t.focus().starts_with("search/"), "held Backspace only clears the text");
    t.press(Key::Backspace); // nothing typed: Back
    assert!(!t.focus().starts_with("search/"), "Backspace with nothing typed goes back");
}

fn menu_and_settings(t: &T) {
    t.act("go:home");
    t.act("menu");
    assert_eq!(t.focus(), "menu/go:mylist");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "menu/go:settings");
    t.press(Key::Escape);
    assert!(!t.vm().get_menu_open());
    assert_eq!(t.focus(), "top/menu", "Back closes the menu onto the profile button");
    t.act("menu");
    t.press(Key::DownArrow);
    t.press(Key::Return);
    assert_eq!(t.vm().get_screen(), "settings");
    // the categories on the left: the keys open each one they reach
    assert_eq!(t.focus(), "settings/scat:account");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "settings/scat:provider");
    assert_eq!(t.vm().get_settings_title(), "Provider");
    // Right goes into the panel, Up and Down stay in it, Left and Back return
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "settings/refresh");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "settings/signout");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "settings/signout", "the panel's end is the end");
    t.press(Key::LeftArrow);
    assert_eq!(t.focus(), "settings/scat:provider");
    t.press(Key::Return);
    assert_eq!(t.focus(), "settings/refresh", "Enter goes into the panel too");
    t.press(Key::Escape);
    assert_eq!(t.focus(), "settings/scat:provider");
    assert_eq!(t.vm().get_screen(), "settings");
    // a category with nothing to press: Right stays
    t.act("scat:shortcuts");
    t.app.with(|c| c.focus_default());
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "settings/scat:shortcuts");
    // a click opens a category, and the pointer passing over one does not
    let (x, y, w, h) = t.app.rect_of("settings/scat:live").unwrap();
    t.stage.hover(x + w / 2.0, y + h / 2.0);
    assert_eq!(t.vm().get_settings_title(), "Shortcuts");
    t.stage.click(x + w / 2.0, y + h / 2.0);
    assert_eq!(t.vm().get_settings_title(), "Live TV");
    assert!(t.vm().get_settings_rows().iter().any(|r| r.title == "Matches" && r.look == 1 && r.on));
    t.act("scat:playback");
    t.act("set:audio");
    assert!(t.vm().get_settings_rows().iter().any(|r| r.title == "Preferred audio" && r.side == "English"));
    t.act("scat:library");
    t.act("confirm:history");
    assert!(t.vm().get_settings_rows().iter().any(|r| r.side == "Press again to clear"));
}

fn player(t: &T) {
    t.act("go:movies");
    t.press(Key::DownArrow);
    let poster = t.focus();
    let id = act_of(&poster)[7..].to_string();
    t.act(&format!("play:{id}"));
    assert_eq!(t.focus(), "player/pl:toggle");
    t.press(Key::Return);
    assert!(t.vm().get_player_buttons().iter().any(|b| b.label == "Play"), "Enter on Pause pauses");
    t.press(Key::Return);
    player_settings(t);
    // after 5 seconds of playing the controls hide; the arrows then seek
    t.stage.wait(5200);
    assert!(!t.vm().get_player().ui, "the controls hide while playing");
    let before = t.app.with(|c| c.p.as_ref().unwrap().pos);
    t.press(Key::RightArrow);
    let after = t.app.with(|c| c.p.as_ref().unwrap().pos);
    assert_eq!(after, before + 10, "Right skips 10 seconds while the controls are hidden");
    t.press(Key::Escape);
    assert!(!t.vm().get_player().show);
    assert_eq!(t.focus(), poster, "closing the player returns to where it was opened from");

    // a live channel that will not play
    let st = t.app.with(|c| c.cat.stations.iter().find(|s| s.variants.len() > 1).unwrap().id.clone());
    t.act(&format!("play:{st}"));
    t.app.with(|c| c.stream_error());
    t.stage.settle();
    assert_eq!(t.focus(), "player/pl:retry");
    assert!(t.vm().get_player().error_meta.ends_with("the provider did not answer."));
    assert!(t.vm().get_error_buttons().iter().any(|b| b.label == "Try another version"));
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "player/pl:otherversion");
    t.press(Key::Return);
    assert!(!t.vm().get_player().error);
    t.press(Key::Escape);
    player_buttons_and_time_bar(t);
    player_episodes(t);
    player_key_modes(t);
}

fn labels(t: &T) -> Vec<String> {
    t.vm().get_player_buttons().iter().map(|b| b.label.to_string()).collect()
}
fn panel_rows(t: &T) -> Vec<String> {
    t.vm().get_panel_items().iter().map(|r| r.title.to_string()).collect()
}

/// A movie's controls in two groups (2026-12-15): −10s, Play/Pause, +10s on the left and
/// Settings alone at the right end. Settings holds Audio and subtitles and the marks.
fn player_settings(t: &T) {
    let l = labels(t);
    assert_eq!(&l[..3], ["−10s", "Pause", "+10s"], "{l:?}");
    assert!(!l.iter().any(|x| x == "Audio and subtitles" || x.starts_with("Mark") || x == "Settings"), "{l:?}");
    assert_eq!(t.vm().get_player_settings_fid(), "player/pl:panel:settings");
    // Right from the last button on the left reaches the mute button, then the volume bar
    // (2026-12-18), where Left and Right change the volume; at 100% Right goes on to
    // Settings, and Left comes back to the bar. The focus starts on Pause (the second).
    assert_eq!(t.focus(), "player/pl:toggle");
    for _ in 0..l.len() - 1 {
        t.press(Key::RightArrow);
    }
    assert_eq!(t.focus(), "player/pl:mute");
    let last = t.vm().get_player_buttons().row_data(l.len() - 1).unwrap().fid.to_string();
    t.press(Key::LeftArrow);
    assert_eq!(t.focus(), last, "Left from mute returns to the last button");
    t.press(Key::RightArrow);
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "player/pl:volbar");
    assert_eq!(t.vm().get_player().vol, 80.0);
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "player/pl:volbar", "Right on the bar raises the volume");
    assert_eq!(t.vm().get_player().vol, 85.0);
    t.press(Key::LeftArrow);
    assert_eq!(t.vm().get_player().vol, 80.0, "Left lowers it");
    for _ in 0..4 {
        t.press(Key::RightArrow);
    }
    assert_eq!(t.vm().get_player().vol, 100.0);
    assert_eq!(t.focus(), "player/pl:volbar");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "player/pl:panel:settings", "at 100% Right goes on to Settings");
    t.press(Key::LeftArrow);
    assert_eq!(t.focus(), "player/pl:volbar", "Left comes back to the bar");
    t.act("pl:panel:settings");
    assert_eq!(t.vm().get_panel_title(), "Settings");
    assert_eq!(panel_rows(t), ["Audio and subtitles", "Mark outro"]);
    assert_eq!(t.focus(), "ppanel/pl:panel:tracks");
    // Audio and subtitles: Back goes back to Settings, Back again closes it
    t.press(Key::Return);
    assert_eq!(t.focus(), "ppanel/pl:audio:Arabic");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_panel_title(), "Settings");
    assert_eq!(t.focus(), "ppanel/pl:panel:tracks");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_player().panel, 0);
    assert_eq!(t.focus(), "player/pl:panel:settings", "closing returns to Settings");
    // the panel's Back button does the same with the mouse; Up from the first row reaches it
    t.act("pl:panel:settings");
    t.act("pl:panel:tracks");
    let click_back = |t: &T| {
        let (x, y, w, h) = t.app.rect_of("ppanel/back").expect("the panel's Back button");
        t.stage.click(x + w / 2.0, y + h / 2.0);
    };
    click_back(t);
    assert_eq!(t.vm().get_panel_title(), "Settings", "Back in Audio and subtitles goes to Settings");
    t.press(Key::UpArrow);
    assert_eq!(t.focus(), "ppanel/back");
    click_back(t);
    assert_eq!(t.vm().get_player().panel, 0, "Back in Settings closes it");
    // S still opens Audio and subtitles directly; Back closes it
    t.stage.type_text("s");
    assert_eq!(t.vm().get_panel_title(), "Audio");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_player().panel, 0);
    // a mark acts at once and the panel closes
    t.act("pl:panel:settings");
    t.act("pl:mark:outro");
    assert_eq!(t.vm().get_player().panel, 0);
    assert!(t.vm().get_toast().starts_with("Credits marked"), "{}", t.vm().get_toast());
    t.act("pl:panel:settings");
    assert_eq!(panel_rows(t), ["Audio and subtitles", "Mark outro", "Clear marks"]);
    t.act("pl:mark:clear");
    assert_eq!(t.vm().get_player().panel, 0);
}

/// A series: Episodes and Next episode on the left; the Episodes panel lists the season
/// playing, the others under their own headings; choosing one plays it.
fn player_episodes(t: &T) {
    let s = t.app.with(|c| c.cat.series.iter().find(|s| s.seasons.len() > 1 && s.seasons[0] > 1).map(|s| s.id.clone()).expect("a series with two seasons"));
    t.act("go:series");
    t.act(&format!("play:{s}:1:1"));
    let l = labels(t);
    assert_eq!(l, ["−10s", "Pause", "+10s", "Episodes", "Next episode"], "{l:?}");
    t.act("pl:panel:settings");
    assert_eq!(panel_rows(t), ["Audio and subtitles", "Mark intro", "Mark outro"]);
    t.press(Key::Escape);
    t.act("pl:panel:episodes");
    assert_eq!(t.vm().get_panel_title(), "Season 1");
    assert_eq!(t.focus(), "ppanel/pl:ep:1:1", "the episode playing has the focus");
    let items: Vec<(i32, String)> = t.vm().get_panel_items().iter().map(|r| (r.kind, r.title.to_string())).collect();
    assert!(items.contains(&(0, "Season 2".to_string())), "{items:?}");
    assert!(t.vm().get_panel_items().iter().any(|r| r.on && r.num == "1"), "the episode playing is marked");
    t.act("pl:ep:1:2");
    assert_eq!(t.vm().get_player().panel, 0);
    assert_eq!(t.app.with(|c| { let p = c.p.as_ref().unwrap(); (p.se, p.ep) }), (1, 2));
    assert_eq!(t.focus(), "player/pl:panel:episodes");
    t.press(Key::Escape);
    assert!(!t.vm().get_player().show);
}

/// Version 3: the keys follow what was clicked last. A click on the video plays or pauses
/// it (once for a double click), hides the controls and gives the keys to the video; a
/// click on the top bar, the bottom panel or a control, or Enter, gives them back to the
/// controls. Moving the mouse shows the controls and leaves the keys where they were.
fn player_key_modes(t: &T) {
    t.act("go:movies");
    let id = t.app.with(|c| c.cat.movies[0].id.clone());
    t.act(&format!("play:{id}"));
    let p = |t: &T| t.app.with(|c| {
        let p = c.p.as_ref().unwrap();
        (p.paused, p.ui, p.video_mode, p.pos, p.vol)
    });
    assert_eq!(t.focus(), "player/pl:toggle");
    assert!(!p(t).2, "the player opens with the keys on the controls");
    // one click on the video pauses, hides the controls and gives the keys to the video
    t.stage.click(960.0, 500.0);
    let (paused, ui, video, pos0, vol0) = p(t);
    assert!(paused && !ui && video, "click: paused {paused}, controls {ui}, video keys {video}");
    assert_eq!(t.focus(), "", "no control keeps the focus");
    t.press(Key::RightArrow);
    assert_eq!(p(t).3, pos0 + 10, "Right seeks 10 s");
    // the mouse moves: the controls show, the keys stay with the video
    t.stage.hover(900.0, 400.0);
    let (_, ui, video, pos1, _) = p(t);
    assert!(ui && video, "a mouse move shows the controls ({ui}) and keeps the video keys ({video})");
    t.press(Key::RightArrow);
    assert_eq!(p(t).3, pos1 + 10, "Right still seeks");
    t.press(Key::UpArrow);
    assert_eq!(p(t).4, (vol0 + 5).min(100), "Up turns the sound up");
    assert_eq!(t.focus(), "", "the arrows did not move between the controls");
    // Enter gives the keys to the controls
    t.press(Key::Return);
    assert!(!p(t).2 && p(t).1, "Enter: controls showing, keys on the controls");
    assert_eq!(t.focus(), "player/pl:toggle");
    let pos2 = p(t).3;
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "player/pl:seek:10", "Right moves between the controls");
    assert_eq!(p(t).3, pos2, "and does not seek");
    // the next click on the video plays again (after a double click's time)
    t.stage.wait(600);
    t.stage.click(960.0, 500.0);
    assert!(!p(t).0 && p(t).2, "the second click plays again");
    // a double click plays or pauses only once
    t.stage.wait(600);
    t.stage.click(960.0, 500.0);
    t.stage.click(960.0, 500.0);
    assert!(p(t).0, "a double click pauses once and does not play again");
    t.stage.wait(600);
    t.stage.click(960.0, 500.0);
    assert!(!p(t).0, "a single click later plays");
    // a click on the top bar gives the keys to the controls
    t.stage.hover(960.0, 30.0);
    assert!(p(t).1 && p(t).2);
    t.stage.click(960.0, 36.0);
    assert!(!p(t).2, "a click on the top bar puts the keys on the controls");
    t.press(Key::RightArrow);
    assert!(t.focus().starts_with("player/"), "the arrows move between the controls: {}", t.focus());
    // ... and so does a click on the bottom panel's free space
    t.stage.wait(600);
    t.stage.click(960.0, 500.0);
    assert!(p(t).2);
    t.stage.hover(1700.0, 1060.0);
    t.stage.click(1700.0, 1062.0);
    assert!(!p(t).2, "a click on the bottom panel puts the keys on the controls");
    // ... and a click on a control
    t.stage.wait(600);
    t.stage.click(960.0, 500.0);
    assert!(p(t).2);
    t.stage.hover(900.0, 400.0);
    let (x, y, w, h) = t.app.rect_of("player/pl:seek:-10").unwrap();
    let before = p(t).3;
    t.stage.click(x + w / 2.0, y + h / 2.0);
    assert!(!p(t).2, "a click on a control puts the keys on the controls");
    assert_eq!(p(t).3, (before - 10).max(0), "and presses it");
    // the controls still hide after 5 s of playing
    t.stage.wait(5200);
    assert!(!p(t).1, "the controls hide after 5 seconds");
    t.press(Key::Escape);
    assert!(!t.vm().get_player().show);
}

/// Quality has its own button and panel; Guide and Shortcuts are gone; the time bar takes
/// the focus and the mouse; a press outside a panel closes it; a long list scrolls.
fn player_buttons_and_time_bar(t: &T) {
    // a channel with many versions: Quality button and panel, every row reachable
    let st = t.app.with(|c| {
        let s = &mut c.cat.stations[0];
        s.variants = (1..=20).map(|i| format!("Version {i}")).collect();
        s.id.clone()
    });
    t.act(&format!("play:{st}"));
    let l = labels(t);
    assert_eq!(&l[..4], ["Previous channel", "Channels", "Next channel", "Quality"], "{l:?}");
    assert!(!l.iter().any(|l| l == "Guide" || l == "Shortcuts" || l == "Start over" || l == "Audio and subtitles"), "{l:?}");
    assert!(t.vm().get_player().title.contains(&*t.app.with(|c| c.cat.stations[0].name.clone())), "a channel's title is its name");
    t.act("pl:panel:settings");
    assert_eq!(panel_rows(t), ["Audio and subtitles"], "live: Audio and subtitles only");
    t.press(Key::Escape);
    t.stage.type_text("g?");
    assert_eq!(t.vm().get_player().panel, 0, "G and ? do nothing now");
    assert_eq!(t.vm().get_screen() == "guide", false);
    // the stream has not reported its audio tracks yet
    t.app.with(|c| c.set_tracks(vec![], vec!["Off".into()], String::new(), "Off".into()));
    t.act("pl:panel:tracks");
    let rows: Vec<String> = t.vm().get_panel_items().iter().map(|r| r.title.to_string()).collect();
    assert!(!rows.iter().any(|r| r == "Quality" || r.starts_with("Version")), "Audio and subtitles only: {rows:?}");
    assert_eq!(rows.first().map(String::as_str), Some("Default"), "no audio tracks reported yet: {rows:?}");
    t.press(Key::Escape);
    t.act("pl:panel:quality");
    assert_eq!(t.vm().get_panel_title(), "Quality");
    assert_eq!(t.vm().get_panel_items().row_count(), 20);
    assert_eq!(t.focus(), "ppanel/pl:quality:Version 1");
    let (_, zy, _, zh) = t.app.zone_rect("ppanel/list").unwrap();
    for i in 2..=20 {
        t.press(Key::DownArrow);
        let fid = format!("ppanel/pl:quality:Version {i}");
        assert_eq!(t.focus(), fid);
        let (_, y, _, h) = t.app.rect_of(&fid).unwrap();
        assert!(y >= zy - 0.5 && y + h <= zy + zh + 0.5, "row {i} fully visible: {y}..{} in {zy}..{}", y + h, zy + zh);
        assert!(y + h <= 1080.0, "row {i} on screen");
    }
    // the wheel scrolls the list back up to the first row, and down again
    let first = "ppanel/pl:quality:Version 1";
    let top_scrolled = t.app.rect_of(first).unwrap().1;
    assert!(top_scrolled < zy, "the first row has scrolled out of view");
    for _ in 0..20 {
        t.stage.wheel(1920.0 - 280.0, 600.0, 120.0);
    }
    let (_, y1, _, _) = t.app.rect_of(first).unwrap();
    assert!(y1 >= zy - 0.5, "the wheel brings the first row back: {y1} vs {zy}");
    for _ in 0..20 {
        t.stage.wheel(1920.0 - 280.0, 600.0, -120.0);
    }
    let (_, y20, _, h20) = t.app.rect_of("ppanel/pl:quality:Version 20").unwrap();
    assert!(y20 + h20 <= zy + zh + 0.5, "and the last row fully into view: {} vs {}", y20 + h20, zy + zh);
    // (the mouse is over the panel now, so it has the focus: choose by action)
    t.act("pl:quality:Version 20");
    assert!(t.vm().get_player().kicker.contains("Version 20"));
    // a press outside the panel closes it
    t.act("pl:panel:quality");
    assert_eq!(t.vm().get_player().panel, 1);
    t.stage.click(300.0, 500.0);
    assert_eq!(t.vm().get_player().panel, 0, "a click outside closes the panel");
    t.press(Key::Escape);

    // a movie: the time bar
    t.act("go:movies");
    let id = t.app.with(|c| c.cat.movies[0].id.clone());
    t.act(&format!("play:{id}"));
    assert_eq!(t.focus(), "player/pl:toggle");
    t.press(Key::UpArrow);
    assert_eq!(t.focus(), "player/pl:seekbar", "Up from the buttons reaches the time bar");
    let pos = |t: &T| t.app.with(|c| c.p.as_ref().unwrap().pos);
    let before = pos(t);
    t.press(Key::RightArrow);
    assert_eq!(pos(t), before + 10);
    t.press(Key::LeftArrow);
    t.press(Key::LeftArrow);
    assert_eq!(pos(t), (before - 10).max(0));
    t.press(Key::DownArrow);
    assert!(t.focus().starts_with("player/pl:"), "Down goes back to the buttons");
    // click at three quarters of the bar
    let (x, y, w, h) = t.app.rect_of("player/pl:seekbar").unwrap();
    assert!(h >= 28.0, "the bar's hit area is 28px high");
    let len = t.app.with(|c| c.p.as_ref().unwrap().len);
    t.stage.click(x + w * 0.75, y + h / 2.0);
    assert!((pos(t) - len * 3 / 4).abs() <= 1, "click jumps: {} of {len}", pos(t));
    // press, drag, release: the seek happens on release
    // (the bar moves a little when the time beside it changes width: measure it again)
    let (x, y, w, h) = t.app.rect_of("player/pl:seekbar").unwrap();
    t.stage.press(x + w * 0.2, y + h / 2.0);
    t.stage.drag_to(x + w * 0.5, y + h / 2.0);
    assert!((pos(t) - len * 3 / 4).abs() <= 1, "no seek while dragging");
    t.stage.release(x + w * 0.5, y + h / 2.0);
    assert!((pos(t) - len / 2).abs() <= 1, "dragged to the middle: {} of {len}", pos(t));
    // the Settings list of shortcuts has no G or ?
    t.press(Key::Escape);
    t.act("go:settings");
    assert!(!t.vm().get_settings_keys().iter().any(|k| k.keys == "G" || k.keys == "?"));
}

/// Esc while the window is full screen only leaves full screen; not full screen it is Back.
/// Backspace leaves the player and keeps full screen (2026-12-18).
fn esc_in_full_screen(t: &T) {
    let win = || t.app.window().window();
    let playing = || t.vm().get_player().show;
    t.act("go:movies");
    let id = t.app.with(|c| c.cat.movies[0].id.clone());
    // full screen, in the player: Esc leaves full screen, the player stays
    t.act(&format!("play:{id}"));
    win().set_fullscreen(true);
    assert!(win().is_fullscreen());
    t.press(Key::Escape);
    assert!(!win().is_fullscreen(), "Esc leaves full screen");
    assert!(playing(), "and stays in the player");
    // not full screen: Esc is Back
    t.press(Key::Escape);
    assert!(!playing(), "Esc not in full screen leaves the player");
    // full screen, in the player: Backspace leaves the player, the window stays full screen
    t.act(&format!("play:{id}"));
    win().set_fullscreen(true);
    t.press(Key::Backspace);
    assert!(!playing(), "Backspace leaves the player");
    assert!(win().is_fullscreen(), "and the window stays full screen");
    win().set_fullscreen(false);
    t.act("go:home");
}

/// The no-internet bar says when the catalogue was really saved, not the sample "20:58".
fn offline_bar(t: &T) {
    let facts = iptviewer_ui::controller::Facts { last_synced: Some("Yesterday 09:15".into()), ..Default::default() };
    t.app.with(|c| {
        c.set_facts(facts);
        c.set_offline(true);
    });
    t.stage.settle();
    let text = t.vm().get_offline_text().to_string();
    assert!(t.vm().get_offline());
    assert_eq!(text, "No internet · showing the catalogue saved yesterday at 09:15. Playback needs a connection.");
    assert!(!text.contains("20:58"), "{text}");
    t.app.with(|c| {
        c.set_offline(false);
        c.set_facts(Default::default());
    });
    t.stage.settle();
}

/// The first poster drawn wholly inside a scrolling area (and on the stage), other than `not`.
fn poster_in_view(t: &T, zid: &str, fids: &[String], not: &str) -> String {
    try_poster_in_view(t, zid, fids, not).unwrap_or_else(|| panic!("no poster in view in {zid}"))
}

/// As [`poster_in_view`], or None when no poster shows whole.
fn try_poster_in_view(t: &T, zid: &str, fids: &[String], not: &str) -> Option<String> {
    let (zx, zy, zw, zh) = t.app.zone_rect(zid).unwrap();
    fids.iter()
        .find(|f| {
            f.as_str() != not
                && t.app.rect_of(f).is_some_and(|(x, y, w, h)| x >= zx.max(0.0) && y >= zy && x + w <= (zx + zw).min(1920.0) && y + h <= zy + zh)
        })
        .cloned()
}

fn click_fid(t: &T, fid: &str) {
    let (x, y, w, h) = t.app.rect_of(fid).unwrap_or_else(|| panic!("{fid} not drawn"));
    t.stage.click(x + w / 2.0, y + h / 2.0);
}

/// The mouse's Back side button, pressed and let go at a point.
fn side_back(t: &T, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowAdapter, WindowEvent};
    let p = slint::LogicalPosition::new(x, y);
    let w = t.stage.window.clone();
    w.window().dispatch_event(WindowEvent::PointerMoved { position: p });
    w.window().dispatch_event(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Back });
    w.window().dispatch_event(WindowEvent::PointerReleased { position: p, button: PointerEventButton::Back });
    t.stage.settle();
}

/// The detail page's Back button and the mouse's Back side button (2026-12-18): a poster
/// opened by a click comes back to that poster, with the same filter and scroll place.
fn detail_back(t: &T) {
    // Movies: a filter, the keys on one poster, then the wheel and a click on another
    t.act("go:movies");
    t.press(Key::Return);
    t.stage.wait(300);
    t.press(Key::RightArrow);
    t.press(Key::Return);
    let filter = t.vm().get_lib_filters().row_data(0).unwrap().label.to_string();
    assert!(filter.starts_with("Language: "), "{filter}");
    t.press(Key::DownArrow);
    let keyed = t.focus();
    assert!(keyed.starts_with("lib/detail:"));
    t.act("fclear:movies");
    // (a filter that keeps the grid long enough to scroll: the first language value has
    // too few; the filter part is checked again below on a short grid)
    let (gx, gy, gw, gh) = t.app.zone_rect("lib/grid").unwrap();
    for _ in 0..3 {
        t.stage.wheel(gx + gw / 2.0, gy + gh / 2.0, -120.0);
    }
    let off = t.app.offset_of("lib/grid");
    assert!(off > 0.0, "the grid scrolled");
    let grid = |t: &T| t.vm().get_lib_rows().iter().flat_map(|r| r.items.iter().map(|p| p.fid.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    let picked = poster_in_view(t, "lib/grid", &grid(t), &keyed);
    click_fid(t, &picked);
    assert_eq!(t.vm().get_screen(), "detail");
    assert!(t.focus().starts_with("detail/play:"), "{}", t.focus());
    // Up from Play reaches Back
    t.press(Key::UpArrow);
    assert_eq!(t.focus(), "detail/back", "Up from Play is Back");
    click_fid(t, "detail/back");
    assert_eq!(t.vm().get_screen(), "movies");
    assert_eq!(t.focus(), picked, "Back lands on the clicked poster, not the one the keys had");
    assert_eq!(t.app.offset_of("lib/grid"), off, "and the grid is where it was");

    // with a filter on: the filter is still on after Back, by the button and the side button
    t.act("go:movies");
    t.act("fopen:movies:Language");
    t.stage.wait(300);
    t.press(Key::RightArrow);
    t.press(Key::Return);
    assert_eq!(t.vm().get_lib_filters().row_data(0).unwrap().label.to_string(), filter);
    let picked = poster_in_view(t, "lib/grid", &grid(t), "");
    click_fid(t, &picked);
    assert_eq!(t.vm().get_screen(), "detail");
    click_fid(t, "detail/back");
    assert_eq!((t.vm().get_screen().to_string(), t.focus()), ("movies".to_string(), picked.clone()));
    assert_eq!(t.vm().get_lib_filters().row_data(0).unwrap().label.to_string(), filter, "the filter is kept");
    // the mouse's Back side button, over a control and over empty space (both away from the
    // grid's posters: a poster under a resting mouse takes the highlight, as after Esc)
    click_fid(t, &picked);
    let (px, py, pw, ph) = t.app.rect_of("detail/back").unwrap();
    side_back(t, px + pw / 2.0, py + ph / 2.0);
    assert_eq!((t.vm().get_screen().to_string(), t.focus()), ("movies".to_string(), picked.clone()), "the side button over a button is Back");
    click_fid(t, &picked);
    side_back(t, px + pw + 300.0, py + ph / 2.0);
    assert_eq!((t.vm().get_screen().to_string(), t.focus()), ("movies".to_string(), picked.clone()), "the side button over empty space is Back");
    assert_eq!(t.vm().get_lib_filters().row_data(0).unwrap().label.to_string(), filter);
    t.act("fclear:movies");

    // Home: scrolled down, a poster clicked, Back. Scrolled a tick at a time until a poster
    // shows whole: Continue watching from the steps before pushes the poster rows down.
    t.act("go:home");
    let (hx, hy, hw, hh) = t.app.zone_rect("home/main").unwrap();
    let home = || t.vm().get_rows().iter().flat_map(|r| r.posters.iter().map(|p| p.fid.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    for _ in 0..12 {
        t.stage.wheel(hx + hw / 2.0, hy + hh / 2.0, -120.0);
        if try_poster_in_view(t, "home/main", &home(), "").is_some() {
            break;
        }
    }
    let off = t.app.offset_of("home/main");
    assert!(off > 0.0, "Home scrolled");
    let picked = poster_in_view(t, "home/main", &home(), "");
    click_fid(t, &picked);
    assert_eq!(t.vm().get_screen(), "detail");
    // Back from the keyboard: a mouse left resting where the page's Back button was would be
    // over a Continue watching tile on Home, and a resting mouse takes the highlight
    t.press(Key::Backspace);
    assert_eq!(t.vm().get_screen(), "home");
    assert_eq!(t.focus(), picked, "Back on Home lands on the clicked poster");
    assert_eq!(t.app.offset_of("home/main"), off, "and Home is scrolled as it was");
    t.act("go:home");
}

/// Copy and paste in the sign-in fields: the edit keys and the right-click menu, on the
/// hidden window's stand-in clipboard.
fn paste_and_menu(t: &T) {
    let clip = |s: &str| *t.stage.clipboard.borrow_mut() = s.to_string();
    let clipped = || t.stage.clipboard.borrow().clone();
    let api = t.app.window().global::<Api>();
    t.act("signout");
    assert_eq!(t.focus(), "login/lg-name", "Sign in starts on the provider's name");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "login/lg-url");

    // keys
    clip("http://sample.test:8080");
    t.stage.ctrl_key("v");
    assert_eq!(api.get_login_address(), "http://sample.test:8080", "Ctrl+V pastes");
    clip("");
    t.stage.ctrl_key("a");
    t.stage.ctrl_key("c");
    assert_eq!(clipped(), "http://sample.test:8080", "Ctrl+A then Ctrl+C copies everything");
    clip("");
    t.stage.ctrl_key("x");
    assert_eq!(api.get_login_address(), "", "Ctrl+X cuts");
    assert_eq!(clipped(), "http://sample.test:8080");
    t.stage.ctrl_key("ر"); // the V key on an Arabic keyboard layout
    assert_eq!(api.get_login_address(), "http://sample.test:8080", "Ctrl+V works on the Arabic layout");
    t.stage.ctrl_key("\u{16}"); // what some keyboards send for Ctrl+V
    assert_eq!(api.get_login_address(), "http://sample.test:8080http://sample.test:8080");
    let shift: slint::SharedString = Key::Shift.into();
    t.stage.ctrl_key("a");
    t.stage.window.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: shift.clone() });
    t.press(Key::Insert);
    t.stage.window.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: shift });
    assert_eq!(api.get_login_address(), "http://sample.test:8080", "Shift+Insert pastes over the selection");

    // the password: paste works, copy and cut give nothing
    t.press_n(Key::DownArrow, 2);
    assert_eq!(t.focus(), "login/lg-pass");
    t.stage.type_text("made-up");
    clip("untouched");
    t.stage.ctrl_key("a");
    t.stage.ctrl_key("c");
    t.stage.ctrl_key("x");
    assert_eq!(clipped(), "untouched", "the password cannot be copied or cut");
    assert_eq!(api.get_login_password(), "made-up");
    clip("pasted-pass");
    t.stage.ctrl_key("v");
    assert_eq!(api.get_login_password(), "pasted-pass", "paste replaces the selected password");

    // where the fields are: the mouse over a field gives it the focus
    let y_of = |fid: &str| -> f32 {
        // the first row where the field takes the focus is its label; the box starts 35px
        // lower and is 68px tall
        for y in (150..1000).step_by(6) {
            t.stage.hover(700.0, y as f32);
            if t.focus() == fid {
                return y as f32 + 62.0;
            }
        }
        panic!("{fid} not found under the mouse")
    };
    let (y_name, y_url, y_user, y_pass) = (y_of("login/lg-name"), y_of("login/lg-url"), y_of("login/lg-user"), y_of("login/lg-pass"));
    assert!(y_name < y_url && y_url < y_user && y_user < y_pass);
    // the name field has the same menu
    api.set_login_name("".into());
    clip("Home");
    t.stage.right_click(700.0, y_name);
    assert_eq!(t.focus(), "login/lg-name");
    t.press(Key::Return);
    assert_eq!(api.get_login_name(), "Home", "menu: Paste into the name");

    // right click: the menu opens on Paste; Enter pastes
    api.set_login_username("".into());
    clip("someone");
    t.stage.right_click(700.0, y_user);
    assert_eq!(t.focus(), "login/lg-user");
    t.press(Key::Return);
    assert_eq!(api.get_login_username(), "someone", "menu: Paste");
    // Select all, then Copy
    clip("");
    t.stage.right_click(700.0, y_user);
    t.press(Key::UpArrow); // from Paste up to Select all
    t.press(Key::Return);
    t.stage.right_click(700.0, y_user);
    t.press(Key::DownArrow);
    t.press(Key::Return);
    assert_eq!(clipped(), "someone", "menu: Select all, then Copy");
    // Cut
    t.stage.right_click(700.0, y_user);
    t.press_n(Key::DownArrow, 2);
    t.press(Key::Return);
    assert_eq!(api.get_login_username(), "", "menu: Cut");
    // while the menu is open the arrows stay in it; Esc closes it and nothing else happens
    t.stage.right_click(700.0, y_user);
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "login/lg-user", "Down moves inside the menu, not to the next field");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "login");
    t.stage.type_text("ab");
    assert_eq!(api.get_login_username(), "ab", "after Esc the keys go to the field again");
    // a click elsewhere closes it
    t.stage.right_click(700.0, y_user);
    t.stage.click(60.0, 60.0);
    t.stage.hover(700.0, y_user);
    t.stage.type_text("c");
    assert_eq!(api.get_login_username(), "abc");
    // by mouse: the first row of the menu is Paste
    clip("!");
    t.stage.right_click(700.0, y_user);
    t.stage.click(700.0 + 60.0, y_user + 8.0 + 26.0);
    assert_eq!(api.get_login_username(), "abc!", "menu: Paste by mouse");

    // the password's menu: Copy and Cut are off, so Down from Paste lands on Select all
    clip("untouched");
    t.stage.right_click(700.0, y_pass);
    assert_eq!(t.focus(), "login/lg-pass");
    t.press(Key::DownArrow);
    t.press(Key::Return); // Select all
    assert_eq!(clipped(), "untouched");
    assert_eq!(api.get_login_password(), "pasted-pass");
    t.stage.click(700.0 + 60.0, y_pass + 8.0 + 52.0 + 26.0); // a click on an empty part of the screen
    clip("new-pass");
    t.stage.right_click(700.0, y_pass);
    t.stage.click(700.0 + 60.0, y_pass + 8.0 + 52.0 + 26.0); // Copy is greyed out: nothing, menu stays
    assert_eq!(clipped(), "new-pass", "the password cannot be copied from the menu");
    t.press(Key::Return); // still on Paste
    // (the click on the empty part dropped the selection, so the paste lands at the caret)
    assert_eq!(api.get_login_password(), "pasted-passnew-pass", "menu: Paste into the password");

    api.set_login_name("".into());
    api.set_login_address("".into());
    api.set_login_username("".into());
    api.set_login_password("".into());
    t.stage.hover(60.0, 60.0);
}

fn sign_in(t: &T) {
    let got = Rc::new(RefCell::new(None));
    let g2 = got.clone();
    t.app.window().global::<Events>().on_sign_in_submitted(move |n, a, u, p| *g2.borrow_mut() = Some((n.to_string(), a.to_string(), u.to_string(), p.len())));
    // no saved providers: the first sign in, with nothing to go back to
    t.app.with(|c| c.set_providers(vec![]));
    t.act("signout");
    assert_eq!(t.vm().get_screen(), "login");
    assert_eq!(t.focus(), "login/lg-name");
    // Enter with nothing typed: an error, and the focus on the first empty field
    t.act("signin");
    assert!(!t.vm().get_login_error().is_empty());
    assert_eq!(t.focus(), "login/lg-name");
    t.stage.type_text("Home");
    t.act("signin");
    assert_eq!(t.vm().get_login_error(), "Enter the provider address, username and password.");
    assert_eq!(t.focus(), "login/lg-url", "then the address");
    // typing goes into the field; Left and Right move the caret, not the focus
    t.stage.type_text("http://sample.test:8080");
    let api = t.app.window().global::<Api>();
    assert_eq!(api.get_login_address(), "http://sample.test:8080");
    t.press(Key::LeftArrow);
    assert_eq!(t.focus(), "login/lg-url", "Left inside the text stays in the field");
    t.press(Key::RightArrow); // back at the end: nothing to the right, the focus stays
    assert_eq!(t.focus(), "login/lg-url");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "login/lg-user", "Down goes to the next field");
    t.stage.type_text("someone");
    t.press(Key::Return);
    assert_eq!(t.focus(), "login/lg-pass", "Enter goes to the next field too");
    t.stage.type_text("made-up");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "login/pwshow", "Right at the end of the text goes to Show");
    t.press(Key::Return);
    assert!(t.vm().get_login_pass_shown());
    t.press(Key::LeftArrow);
    assert_eq!(t.focus(), "login/lg-pass");
    t.press(Key::UpArrow);
    assert_eq!(t.focus(), "login/lg-user");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "login", "Back does nothing on the first sign-in");
    t.act("signin");
    assert_eq!(got.borrow().clone(), Some(("Home".into(), "http://sample.test:8080".into(), "someone".into(), 7)));
    assert_eq!(api.get_login_password(), "", "the screens drop the password once it is handed over");
    assert_eq!(t.vm().get_screen(), "sync");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "sync", "Back does nothing during the first sync");
    t.stage.wait(4000);
    assert_eq!(t.vm().get_screen(), "home", "the first sync ends on Home");
}

/// A press outside the profile menu, the Live TV filter panel, or the Movies value row
/// closes it, as Esc does.
fn click_outside(t: &T) {
    t.act("go:home");
    t.act("menu");
    assert!(t.vm().get_menu_open());
    t.stage.click(400.0, 700.0);
    assert!(!t.vm().get_menu_open(), "a click outside closes the menu");
    assert_eq!(t.vm().get_screen(), "home", "and does nothing else");

    t.act("go:live");
    t.act("fopen:live:Country");
    assert!(t.vm().get_fpanel_show());
    t.stage.click(300.0, 600.0);
    assert!(!t.vm().get_fpanel_show(), "a click outside closes the filter panel");

    t.act("go:movies");
    t.act("fopen:movies:Language");
    t.stage.wait(400);
    assert!(t.vm().get_lib_values_show());
    t.stage.click(400.0, 900.0);
    assert!(!t.vm().get_lib_values_show(), "a click on the grid closes the value row");
    assert_eq!(t.vm().get_screen(), "movies", "without opening a title");
}

/// The Providers screen, Switch provider in the menu, Back from Sign in, Remove asked
/// twice, and Settings › TMDB key.
fn providers_and_settings(t: &T) {
    use iptviewer_ui::controller::ProviderRow;
    let chosen = Rc::new(RefCell::new(vec![]));
    let c2 = chosen.clone();
    let ev = t.app.window().global::<Events>();
    ev.on_provider_chosen(move |id| c2.borrow_mut().push(format!("open {id}")));
    let c3 = chosen.clone();
    ev.on_provider_removed(move |id| c3.borrow_mut().push(format!("remove {id}")));
    let c4 = chosen.clone();
    ev.on_provider_add(move || c4.borrow_mut().push("add".into()));
    t.app.with(|c| {
        c.set_providers(vec![
            ProviderRow { id: "p1".into(), name: "Home".into(), status: "Active until 1 January 2030".into(), tone: 1, synced: "Last synced today at 20:58".into() },
            ProviderRow { id: "p2".into(), name: "Backup".into(), status: "Checking…".into(), tone: 0, synced: String::new() },
        ])
    });
    t.act("go:home");
    t.act("menu");
    let items: Vec<String> = t.vm().get_menu_items().iter().map(|r| r.title.to_string()).collect();
    assert_eq!(items, ["My list", "Settings", "Switch provider", "Sign out"]);
    t.act("go:providers");
    assert_eq!(t.vm().get_screen(), "providers");
    assert_eq!(t.focus(), "providers/prov:p1");
    assert_eq!(t.vm().get_provider_rows().row_count(), 2);
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "providers/prov:p2");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "providers/provedit:p2", "Right reaches the row's Edit");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "providers/provdel:p2", "then its Remove");
    // the Remove button's focus ring (8px outside it) is inside the list, not cut off
    let (zx, _, zw, _) = t.app.zone_rect("providers/list").unwrap();
    let (rx, _, rw, _) = t.app.rect_of("providers/provdel:p2").unwrap();
    assert!(rx + rw + 8.0 <= zx + zw + 0.5, "the ring fits: {} vs {}", rx + rw + 8.0, zx + zw);
    t.press(Key::Return);
    assert!(t.vm().get_provider_rows().row_data(1).unwrap().confirm, "the first press asks again");
    assert!(chosen.borrow().is_empty());
    t.press(Key::Return);
    assert_eq!(chosen.borrow().last().map(String::as_str), Some("remove p2"));
    assert_eq!(t.vm().get_provider_rows().row_count(), 1);
    // the status updates while the list shows, without moving the focus
    t.app.with(|c| c.set_providers(vec![ProviderRow { id: "p1".into(), name: "Home".into(), status: "Can't be reached".into(), tone: 2, synced: String::new() }]));
    t.stage.settle();
    assert_eq!(t.vm().get_provider_rows().row_data(0).unwrap().status, "Can't be reached");
    t.act("provadd");
    assert_eq!(chosen.borrow().last().map(String::as_str), Some("add"));
    assert_eq!(t.vm().get_screen(), "login");
    assert!(t.vm().get_login_can_back());
    assert_eq!(t.focus(), "login/lg-name");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "providers", "Esc on Sign in (in the name field) returns to the list");
    t.act("provadd");
    t.act("go:providers");
    assert_eq!(t.vm().get_screen(), "providers", "so does its Back button");
    // Edit: the same form as "Edit provider", the name filled in, the password empty
    t.act("provedit:p1");
    assert_eq!(t.vm().get_screen(), "login");
    assert!(t.vm().get_login_edit());
    assert_eq!(t.app.window().global::<Api>().get_login_name(), "Home");
    assert_eq!(t.app.window().global::<Api>().get_login_password(), "");
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "providers");
    assert!(!t.vm().get_login_edit() || t.vm().get_screen() != "login");
    t.press(Key::UpArrow);
    t.press(Key::Return);
    assert_eq!(chosen.borrow().last().map(String::as_str), Some("open p1"));

    // Settings: no TMDB key any more (version 3); About credits TVmaze
    t.app.with(|c| c.go("settings", None, false));
    let mut rows: Vec<String> = vec![];
    for i in 0..t.vm().get_settings_cats().row_count() {
        let c = t.vm().get_settings_cats().row_data(i).unwrap();
        t.act(act_of(&c.fid));
        rows.extend(t.vm().get_settings_rows().iter().map(|r| r.title.to_string()));
    }
    assert!(!rows.iter().any(|r| r.contains("TMDB") || r == "Posters"), "{rows:?}");
    assert!(rows.iter().any(|r| r == "Series posters and details from TVmaze.com (CC BY-SA)"), "{rows:?}");
    t.press(Key::DownArrow);
    assert!(t.focus().starts_with("settings/"), "the keys work on Settings: {}", t.focus());
}

/// The frameless window's buttons: mouse only, never in the arrow-key path.
fn window_buttons(t: &T) {
    let got = Rc::new(RefCell::new(vec![]));
    let g2 = got.clone();
    t.app.window().global::<Events>().on_window_action(move |a| g2.borrow_mut().push(a.to_string()));
    t.vm().set_frameless(true);
    t.act("go:home");
    // the profile circle sits 16px before the buttons: the mouse over it gives it the focus
    t.stage.hover(1920.0 - 80.0 - 152.0 - 16.0 - 24.0, 48.0);
    assert_eq!(t.focus(), "top/menu");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "top/menu", "the window buttons are not reached with the arrows");
    // minimise, maximise, close: 48px buttons 4px apart after the profile circle
    let x0 = 1920.0 - 80.0 - 152.0;
    t.stage.click(x0 + 24.0, 48.0);
    t.stage.click(x0 + 52.0 + 24.0, 48.0);
    t.stage.click(x0 + 104.0 + 24.0, 48.0);
    assert_eq!(*got.borrow(), ["minimize", "maximize", "close"]);
    t.vm().set_frameless(false);
}

/// Settings › Sync across devices (not in the mockup, 2026-12-19): the IPTViewer account
/// screen's keys, the checks before anything is sent, Back, and Sign out of sync.
fn account_screen(t: &T) {
    let sent = Rc::new(RefCell::new(vec![]));
    let s2 = sent.clone();
    t.app.window().global::<Events>().on_account_sign_in(move |e, p, create| s2.borrow_mut().push(format!("{e} {} {create}", p.chars().count())));
    let api = t.app.window().global::<Api>();
    let rows = || t.vm().get_settings_rows().iter().map(|r| (r.title.to_string(), r.side.to_string())).collect::<Vec<_>>();
    t.app.with(|c| c.go("settings", None, false));
    t.stage.settle();
    assert_eq!(rows(), [("Sync across devices".to_string(), "Off".to_string())]);
    assert_eq!(t.focus(), "settings/scat:account", "Settings starts on its first category");
    click_fid(t, "settings/go:account");
    assert_eq!(t.vm().get_screen(), "account");
    assert_eq!(t.focus(), "account/ac-email", "it starts on the email");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "account/ac-pass");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "account/acsignin");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "account/accreate");
    t.press(Key::RightArrow);
    assert_eq!(t.focus(), "account/back");
    t.press(Key::DownArrow);
    assert_eq!(t.focus(), "account/acforgot");
    // checked before anything is sent
    api.set_account_email("viewer@example.test".into());
    api.set_account_password("short".into());
    t.act("acsignin");
    assert_eq!(t.vm().get_account_message(), iptviewer_core::cloud::MSG_WEAK);
    assert_eq!(t.focus(), "account/ac-pass");
    api.set_account_email("not an email".into());
    t.act("accreate");
    assert_eq!(t.vm().get_account_message(), iptviewer_core::cloud::MSG_BAD_EMAIL);
    assert_eq!(t.focus(), "account/ac-email");
    assert!(sent.borrow().is_empty());
    // Esc in a field goes back to Settings, and the password is not kept
    t.press(Key::Escape);
    assert_eq!(t.vm().get_screen(), "settings");
    assert_eq!(api.get_account_password(), "");
    assert_eq!(t.focus(), "settings/go:account", "back on the row that opened it");
    // the Back button too
    t.act("go:account");
    assert_eq!(t.vm().get_account_message(), "", "it opens with no message");
    t.act("back");
    assert_eq!(t.vm().get_screen(), "settings");
    // signed in (the sample answers at once): Settings shows the account
    t.act("go:account");
    api.set_account_email("viewer@example.test".into());
    api.set_account_password("long-enough-1".into());
    assert_eq!(t.focus(), "account/ac-pass", "an email already typed: it starts on the password");
    t.press(Key::Return);
    assert_eq!(t.focus(), "account/acsignin", "Enter in a field moves on, as on Sign in");
    t.press(Key::Return);
    assert_eq!(*sent.borrow(), ["viewer@example.test 13 false"]);
    assert_eq!(api.get_account_password(), "", "the password is emptied once handed over");
    assert_eq!(t.vm().get_screen(), "settings");
    let r = rows();
    assert!(r.contains(&("Signed in as".to_string(), "viewer@example.test".to_string())), "{r:?}");
    assert!(r.iter().any(|x| x.0 == "Sync now"));
    // Sign out of sync asks twice
    t.act("acout");
    assert!(rows().contains(&("Sign out of sync".to_string(), "Press again to sign out".to_string())));
    t.act("acout");
    assert!(rows().contains(&("Sync across devices".to_string(), "Off".to_string())));
}