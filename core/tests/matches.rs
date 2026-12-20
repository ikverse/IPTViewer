//! Matches from beIN's real schedule (a cut of 18–21 December 2026, `fixtures/bein_*.json`).

use iptviewer_core::Channel;
use iptviewer_core::labels::days_from_civil;
use iptviewer_core::matches::*;

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
    days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60
}

/// A provider list with the beIN channels written the way the user's provider writes them.
fn provider() -> Vec<Channel> {
    let mut names: Vec<(String, Vec<String>)> = vec![("MBC 1".into(), vec!["MBC 1 HD".into()])];
    for n in 1..=9 {
        names.push((format!("BEIN SPORT {n}"), vec![format!("BEIN SPORT {n} HQ"), format!("BEIN SPORT {n} NANO"), format!("BEIN SPORT {n} PURE 4/8M")]));
    }
    for n in 1..=3 {
        names.push((format!("beIN SPORTS XTRA {n}"), vec![format!("beIN SPORTS XTRA {n} 720")]));
    }
    names.push(("BEIN-SPORTS NEWS".into(), vec![]));
    names.into_iter().enumerate().map(|(i, (name, raws))| Channel { index: i, number: i + 1, name, raws, ..Channel::default() }).collect()
}

fn loaded() -> Store {
    let mut st = Store::default();
    read_channels(&mut st, &fixture("bein_tv_channel.json"), at(2026, 12, 18, 19, 0)).unwrap();
    read_schedule(&mut st, &fixture("bein_tv_event.json"), at(2026, 12, 18, 19, 0)).unwrap();
    st
}

#[test]
fn schedule_keeps_live_football_once() {
    let st = loaded();
    let names: Vec<String> = st.matches.iter().map(|m| format!("{} v {}", m.home, m.away)).collect();
    // no NBA, NFL, swimming; replays dropped; the same match on several channels is one
    assert!(names.iter().all(|n| !n.contains("Atlanta") && !n.contains("Seahawks") && !n.contains("ISL")), "{names:?}");
    assert_eq!(names.iter().filter(|n| n.starts_with("Liverpool")).count(), 1, "{names:?}");
    let lfc = st.matches.iter().find(|m| m.home == "Liverpool").unwrap();
    let chans: Vec<&str> = lfc.airings.iter().map(|a| a.channel.as_str()).collect();
    assert_eq!(chans.len(), 3, "{chans:?}");
    assert!(names.contains(&"Sable-sur-Sarthe v Stade Rennais".to_string()), "{names:?}");
    assert!(names.contains(&"Beşiktaş v Çaykur Rizespor".to_string()), "{names:?}");
    assert_eq!(st.matches.iter().find(|m| m.home == "Al Ahly FC").unwrap().competition, "CAF Confederation Cup");
}

#[test]
fn a_bad_answer_keeps_the_saved_schedule() {
    let mut st = loaded();
    let before = st.matches.clone();
    assert!(read_schedule(&mut st, "<html>busy</html>", at(2026, 12, 18, 22, 0)).is_err());
    assert_eq!(st.matches, before);
    assert!(st.failed);
    assert!(!schedule_due(&st, at(2026, 12, 18, 22, 5)));
    assert!(schedule_due(&st, at(2026, 12, 18, 22, 10)));
    // the view still shows it, saying when it is from
    let v = view(&st, &provider(), at(2026, 12, 18, 22, 0), "All", DAYS_WIDE);
    assert_eq!(v.state, "ok");
    assert_eq!(v.stale, "Schedule from 21:00");
}

#[test]
fn the_address_asks_for_live_rows_on_the_providers_channels() {
    let st = loaded();
    let url = schedule_url(&st, &Sources::default(), &provider(), at(2026, 12, 18, 19, 0), DAYS_WIDE).unwrap();
    assert!(url.contains("isLive=true") && url.contains("limit=5000"), "{url}");
    assert!(url.contains("endAfter=2026-12-18T15%3A00%3A00.000Z") && url.contains("startBefore=2026-12-25T19%3A00%3A00.000Z"), "{url}");
    // beIN SPORTS 1 is asked for; EN 1 (not carried) is not
    assert!(url.contains("7836FEA9-6B39-4A1A-8352-DC5FCB97A16C"), "{url}");
    assert!(!url.contains("8C1EC4FC-35E6-4866-A75D-37FCFAE18839"), "{url}");
    // a provider with no beIN channel asks for nothing
    assert!(schedule_url(&st, &Sources::default(), &provider()[..1], 0, 7).is_none());
}

#[test]
fn cards_in_egypt_time_on_the_providers_channels() {
    let st = loaded();
    let chans = provider();
    let now = at(2026, 12, 19, 17, 30); // 19:30 in Egypt
    let v = view(&st, &chans, now, "All", DAYS_WIDE);
    assert_eq!(v.state, "ok");
    assert_eq!(v.groups[0].title, "Live now");
    let lfc = v.groups[0].cards.iter().find(|c| c.home == "Liverpool").unwrap();
    // only beIN SPORTS 1 is carried (EN 1 and 4K are not): its start, 17:28 UTC, is 19:28
    assert_eq!(lfc.time, "19:28");
    assert!(lfc.live);
    assert_eq!(lfc.note, "since 19:28");
    assert_eq!(lfc.channels.len(), 1);
    assert_eq!(chans[lfc.channels[0].index].name, "BEIN SPORT 1");
    assert_eq!(lfc.competition, "Premier League");
    let zam = v.groups[0].cards.iter().find(|c| c.home == "Zamalek").unwrap();
    assert_eq!(chans[zam.channels[0].index].name, "BEIN SPORT 2");
    assert_eq!(v.live, v.groups[0].cards.len());
    // coming matches under their Egypt days
    let titles: Vec<&str> = v.groups.iter().map(|g| g.title.as_str()).collect();
    assert!(titles.contains(&"Tomorrow · Sun 20 Dec"), "{titles:?}");
    // the Turkish match is on XTRA 2, which the provider carries
    let bes = v.groups.iter().flat_map(|g| &g.cards).find(|c| c.home.starts_with("Be")).unwrap();
    assert_eq!(chans[bes.channels[0].index].name, "beIN SPORTS XTRA 2");
    // filters: All first, then each competition; an unknown filter falls back to All
    assert_eq!(v.filters[0], "All");
    assert!(v.filters.contains(&"CAF Champions League".to_string()));
    let only = view(&st, &chans, now, "CAF Champions League", DAYS_WIDE);
    assert!(only.groups.iter().flat_map(|g| &g.cards).all(|c| c.competition == "CAF Champions League"));
    assert_eq!(view(&st, &chans, now, "Nothing", DAYS_WIDE).filter, "All");
    // ended matches leave the list; ids stay the same
    let later = view(&st, &chans, at(2026, 12, 21, 23, 0), "All", DAYS_WIDE);
    assert!(later.groups.iter().flat_map(|g| &g.cards).all(|c| c.end > at(2026, 12, 21, 23, 0)));
    assert_eq!(lfc.id, view(&st, &chans, now + 60, "All", DAYS_WIDE).groups[0].cards.iter().find(|c| c.home == "Liverpool").unwrap().id);
}

#[test]
fn empty_and_first_states() {
    let st = Store::default();
    assert_eq!(view(&st, &provider(), 0, "All", DAYS_TV).state, "loading");
    let mut failed = Store::default();
    schedule_failed(&mut failed, 100);
    let v = view(&failed, &provider(), 200, "All", DAYS_TV);
    assert_eq!((v.state.as_str(), v.message.as_str()), ("failed", "Couldn't load the match schedule."));
    let mut none = Store::default();
    read_schedule(&mut none, r#"{"rows":[]}"#, 100).unwrap();
    assert_eq!(view(&none, &provider(), 200, "All", DAYS_TV).message, "No matches on beIN in the next 3 days.");
}

#[test]
fn saved_text_round_trip() {
    let st = loaded();
    assert_eq!(Store::from_text(&st.to_text()), st);
    assert_eq!(Store::from_text("damaged"), Store::default());
}

#[test]
fn logos_from_espn_then_thesportsdb() {
    let src = Sources::default();
    let mut st = loaded();
    let chans = provider();
    let now = at(2026, 12, 19, 17, 30);
    let v = view(&st, &chans, now, "All", DAYS_WIDE);
    let cards: Vec<&Card> = v.groups.iter().flat_map(|g| &g.cards).collect();
    let steps = logo_steps(&st, &src, &cards, now);
    // ESPN first, once per league and day
    let espn: Vec<&LogoStep> = steps.iter().filter(|s| s.service == "espn").collect();
    assert!(espn.iter().any(|s| s.key == "eng.1|20261219" && s.url.ends_with("/soccer/eng.1/scoreboard?dates=20261219")), "{espn:?}");
    assert_eq!(espn.iter().filter(|s| s.key == "eng.1|20261219").count(), 1);
    let first = espn.iter().find(|s| s.key == "eng.1|20261219").unwrap();
    let body = r#"{"events":[{"competitions":[{"competitors":[
        {"team":{"displayName":"Liverpool","logo":"https://a.espncdn.com/i/teamlogos/soccer/500/364.png"}},
        {"team":{"displayName":"Tottenham Hotspur","logo":"https://a.espncdn.com/i/teamlogos/soccer/500/367.png"}}]}]}]}"#;
    assert_eq!(read_logos(&mut st, &src, first, body, now), 2);
    let v = view(&st, &chans, now, "All", DAYS_WIDE);
    let lfc = v.groups[0].cards.iter().find(|c| c.home == "Liverpool").unwrap();
    assert_eq!(lfc.home_logo, "https://a.espncdn.com/combiner/i?img=/i/teamlogos/soccer/500/364.png&h=80&w=80");
    assert!(logo_allowed(&src, &lfc.home_logo));
    // not asked again
    let cards: Vec<&Card> = v.groups.iter().flat_map(|g| &g.cards).collect();
    assert!(!logo_steps(&st, &src, &cards, now).iter().any(|s| s.key == "eng.1|20261219"));

    // TheSportsDB: "OM" is looked up as Marseille; a loose answer ("Oman") is refused
    let om = LogoStep { service: "tsdb".into(), key: "OM".into(), url: String::new() };
    let oman = r#"{"teams":[{"strTeam":"Oman","strSport":"Soccer","strBadge":"https://r2.thesportsdb.com/images/media/team/badge/oman.png"}]}"#;
    assert_eq!(read_logos(&mut st, &src, &om, oman, now), 0);
    assert_eq!(st.logos.get(&team_key("OM")).unwrap().url, "");
    // tried again only after a week
    assert!(!logo_steps(&st, &src, &cards, now + 86400).iter().any(|s| s.key == "OM"));
    let ok = r#"{"teams":[{"strTeam":"Marseille","strTeamAlternate":"Olympique de Marseille, OM","strSport":"Soccer","strBadge":"https://r2.thesportsdb.com/images/media/team/badge/om.png"}]}"#;
    assert_eq!(read_logos(&mut st, &src, &om, ok, now + 8 * 86400), 1);
    assert_eq!(st.logos.get(&team_key("OM")).unwrap().url, "https://r2.thesportsdb.com/images/media/team/badge/om.png/tiny");
    // a team with an esports namesake: only football counts
    let psg = LogoStep { service: "tsdb".into(), key: "PSG".into(), url: String::new() };
    let esports = r#"{"teams":[{"strTeam":"PSG Talon","strSport":"ESports","strBadge":"https://r2.thesportsdb.com/images/media/team/badge/x.png"}]}"#;
    assert_eq!(read_logos(&mut st, &src, &psg, esports, now), 0);
}
