//! With video drawn under the window (FemtoVG underlay), the player must leave the video
//! area transparent, and the screens must come back when it closes. Drawn headless with the
//! software renderer into a transparent buffer.

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::Screens;
use slint::platform::Key;
use slint::ComponentHandle;

#[test]
fn player_leaves_the_video_area_transparent() {
    let stage = Stage::install(960, 540);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();

    // without the underlay the player draws its stand-in picture
    let st = app.with(|c| c.cat.stations[0].id.clone());
    app.act(&format!("play:{st}"));
    stage.settle();
    assert_eq!(stage.pixel(480, 270).alpha, 255, "stand-in picture is opaque");

    // with it, the middle of the screen is left for the video
    app.set_video_underlay(true);
    stage.settle();
    let mid = stage.pixel(480, 270);
    assert_eq!(mid.alpha, 0, "video area is transparent, got {mid:?}");
    // the bottom shading and the controls are still drawn
    assert!(stage.pixel(480, 530).alpha > 0, "the bottom shading stays");

    // the error state keeps a translucent dark layer, not an opaque one
    app.with(|c| c.stream_error());
    stage.settle();
    let a = stage.pixel(480, 400).alpha;
    assert!(a > 0 && a < 255, "error layer is translucent, alpha {a}");

    // closing the player brings the screen back, opaque
    stage.key(&k(Key::Escape));
    stage.key(&k(Key::Escape));
    assert!(!app.window().global::<iptviewer_ui::Vm>().get_player().show);
    assert_eq!(stage.pixel(480, 270).alpha, 255, "the screen is back after the player closes");
}
