// Puts the brand icon inside iptviewer.exe, so Explorer and a pinned taskbar button show it.
// The running window's icon is set separately, in the ui crate's app.slint.
fn main() {
    let ico = "../../../brand/icon.ico";
    println!("cargo:rerun-if-changed={ico}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico);
        res.compile().expect("could not put the icon into iptviewer.exe");
    }
}
