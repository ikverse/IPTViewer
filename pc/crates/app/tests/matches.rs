//! Live TV › Matches on PC: the schedule from a made-up beIN server, linked to the provider's
//! beIN channel, a card that plays it, the team logo, and Settings › Matches.

mod common;
use common::*;

#[test]
fn matches_in_live_tv() {
    let beins = FakeMatches::start();
    beins.use_here();
    let server = Server::start();
    server.set(|p| p.bein = true);
    let mut t = T::new("matches", TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home after the first sync", |t| t.app.screen() == "home");
    // the channel list, then the schedule for the provider's beIN channel only
    t.until("the schedule", |_| beins.requests().iter().any(|r| r.starts_with("/api/opta/tv-event")));
    let ev = beins.requests().into_iter().find(|r| r.starts_with("/api/opta/tv-event")).unwrap();
    assert!(ev.contains("isLive=true") && ev.contains("channelIds=C1") && !ev.contains("C2"), "{ev}");
    assert!(t.paths.matches().is_file());
    // Matches heads Live TV with its live count
    t.act("go:live");
    t.until("Matches with 1 live", |t| t.vm().get_live_cats().iter().any(|c| c.label == "Matches" && c.small == "1 live" && c.dot));
    t.act("lcat:Matches");
    assert!(t.vm().get_live_matches());
    let rows = t.vm().get_m_rows();
    use slint::Model;
    assert_eq!(rows.row_data(0).unwrap().title, "Live now");
    let card = rows.row_data(1).unwrap().cards.row_data(0).unwrap();
    assert_eq!((card.home.as_str(), card.away.as_str(), card.competition.as_str()), ("Arsenal", "Chelsea", "Premier League"));
    assert!(card.live && card.channel.as_str() == "▶ BEIN SPORT 1" && card.note.starts_with("since "), "{card:?}");
    // the logo from ESPN's scoreboard fades in; Chelsea keeps its initials
    t.until("the Arsenal logo", |t| t.vm().get_m_rows().row_data(1).unwrap().cards.row_data(0).unwrap().home_has);
    assert!(std::fs::read_dir(t.paths.teams()).unwrap().count() >= 1, "logo kept on disk");
    // the card plays the channel; Back returns to the card
    let fid = card.fid.to_string();
    t.act(&format!("mplay:{}", fid.split_once("mplay:").unwrap().1));
    t.until("playing", |t| !t.video.loads().is_empty());
    assert!(t.video.loads()[0].0.ends_with("/14.ts") || t.video.loads()[0].0.contains("/14"), "{:?}", t.video.loads());
    // Settings › Matches off hides it
    t.act("pl:close");
    t.act("go:settings");
    t.act("set:matches");
    t.act("go:live");
    assert!(!t.vm().get_live_cats().iter().any(|c| c.label == "Matches"));
    assert!(!t.vm().get_live_matches());
}
