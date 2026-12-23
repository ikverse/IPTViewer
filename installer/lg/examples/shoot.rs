//! Pictures of every LG installer screen, drawn in memory (no window on screen), with made-up TVs.
//!     cargo run -p iptviewer-installer-lg --example shoot -- ../docs/images/installer-lg

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, ModelRc, PhysicalSize, VecModel};

slint::include_modules!();

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

const W: u32 = 1040;
const H: u32 = 720;

fn save(window: &MinimalSoftwareWindow, clock: &Cell<Duration>, path: &Path) {
    clock.set(clock.get() + Duration::from_millis(400));
    slint::platform::update_timers_and_animations();
    let mut buf = vec![PremultipliedRgbaColor::default(); (W * H) as usize];
    for _ in 0..3 {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, W as usize);
        });
    }
    let mut bytes = Vec::with_capacity((W * H * 3) as usize);
    for p in &buf {
        bytes.extend_from_slice(&[p.red, p.green, p.blue]);
    }
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), W, H);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&bytes).unwrap();
    println!("{}", path.display());
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("give an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let clock = Rc::new(Cell::new(Duration::ZERO));
    slint::platform::set_platform(Box::new(Headless { window: window.clone(), clock: clock.clone() })).unwrap();
    let w = AppWindow::new().unwrap();
    w.show().unwrap();
    window.set_size(PhysicalSize::new(W, H));
    w.set_version("IPTViewer Installer for LG TV 0.1.0".into());
    let shot = |name: &str| save(&window, &clock, &out.join(format!("{name}.png")));

    w.set_screen(0);
    shot("0-welcome");

    w.set_screen(1);
    shot("1-devmode");

    w.set_screen(2);
    w.set_searching(true);
    w.set_search_progress(0.42);
    shot("2a-searching");
    w.set_searching(false);
    let tvs = vec![
        Tv { name: "[LG] webOS TV OLED55C1".into(), model: "OLED55C14LB".into(), ip: "192.168.1.50".into(), status: "Ready".into(), ready: true },
        Tv { name: "Bedroom".into(), model: "43UQ75006LF".into(), ip: "192.168.1.61".into(), status: "Developer mode is off".into(), ready: false },
        Tv { name: "LG TV".into(), model: "".into(), ip: "192.168.1.72".into(), status: "Key Server is off".into(), ready: false },
    ];
    w.set_tvs(ModelRc::new(VecModel::from(tvs)));
    w.set_typed_ip("".into());
    shot("2b-found");
    w.set_connecting(true);
    shot("2c-connecting");
    w.set_connecting(false);

    w.set_tv_name("[LG] webOS TV OLED55C1".into());
    w.set_screen(3);
    shot("3a-passphrase");
    w.set_passphrase("A1B2C3".into());
    shot("3b-passphrase-typed");
    w.set_passphrase_busy(true);
    shot("3c-passphrase-key");
    w.set_passphrase_busy(false);
    w.set_passphrase_wrong(true);
    shot("3d-passphrase-wrong");
    w.set_passphrase_wrong(false);
    w.set_passphrase("".into());
    w.set_key_renewed(true);
    shot("3e-passphrase-new-key");
    w.set_key_renewed(false);

    w.set_screen(4);
    w.set_progress(0.54);
    w.set_progress_text("Sending the app to the TV (74%)".into());
    shot("4-installing");

    w.set_screen(5);
    w.set_session_line("Developer mode on this TV runs for about 49 hours more.".into());
    shot("5a-done");
    w.set_extending(true);
    shot("5b-done-extending");
    w.set_extending(false);
    w.set_session_line("Extended: developer mode on this TV now runs for about 41 days more.".into());
    shot("5c-done-extended");

    w.set_screen(6);
    w.set_problem_title("The TV's Key Server is off".into());
    w.set_problem_text("On the TV, open the Developer Mode app and switch Key Server on. Leave that app open, then try again.".into());
    w.set_problem_detail("nothing answers on 192.168.1.50 port 9991".into());
    w.set_problem_can_remove(false);
    w.set_problem_back_label("Pick another TV".into());
    shot("6a-problem");
    w.set_problem_title("The TV did not install the app".into());
    w.set_problem_text("Restart the TV and try again. If IPTViewer is already on it from an earlier install, removing the old one often helps (that clears its saved sign-in and watch positions).".into());
    w.set_problem_detail("the TV's install service said: FAILED_IPKG_INSTALL (error -5)".into());
    w.set_problem_can_remove(true);
    shot("6b-problem-install");

    w.set_screen(7);
    w.set_session_line("Developer mode on this TV runs for about 12 hours more.".into());
    shot("7-known-tv");
}
