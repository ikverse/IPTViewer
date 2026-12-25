//! The brain for the Samsung TV: the shared core built to WebAssembly, run in a Web Worker
//! (`worker.ts`). The screens reach it through `client.ts`, which gives them the `Brain` of
//! `samsung/contract/brain.d.ts`. The calls themselves are answered by the brain shared with
//! the Android app (`core-brain/`); this file is the WebAssembly side only.
//!
//! Only text, bytes and whole numbers that fit a JavaScript number cross between JavaScript
//! and WebAssembly: Chromium 69 cannot pass 64-bit numbers. Each call answers with JSON:
//! `{ "ok": value, "saves": { "library"?: text, "settings"?: text } }` or
//! `{ "err": { "kind": …, "message": … } }`. Error texts never carry the login.

use iptviewer_core_brain::Brain;
use serde_json::json;
use wasm_bindgen::prelude::*;

// ------------------------------------------------------------------ memory

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// Rust's memory manager grows the WebAssembly memory only as each allocation needs it, in
/// 64 KB steps: loading the catalogue grew it 320 times. On the TV's browser each growth may
/// copy the whole memory (and hold the old and new copies at once). So after the memory has
/// grown, this grows it once more by an eighth (at least 2 MB), kept free for what comes
/// next: hundreds of growths become a dozen, for a few megabytes held spare.
struct GrowAhead;

const PAGE: usize = 65536;
static PAGES: AtomicUsize = AtomicUsize::new(0);
static GROWS: AtomicUsize = AtomicUsize::new(0);
static AHEAD: AtomicBool = AtomicBool::new(false);

fn pages_now() -> usize {
    core::arch::wasm32::memory_size(0)
}

/// Notes a growth (counted for `memory_report`); returns whether there was one.
fn grew() -> bool {
    let now = pages_now();
    let last = PAGES.swap(now, Relaxed);
    if now == last {
        return false;
    }
    if last != 0 {
        GROWS.fetch_add(1, Relaxed);
    }
    true
}

fn after_alloc() {
    if !grew() || AHEAD.swap(true, Relaxed) {
        return;
    }
    let extra = (pages_now() * PAGE / 8).max(2 << 20);
    if let Ok(l) = Layout::from_size_align(extra, 16) {
        // taken and given back at once: the manager keeps it as free memory
        unsafe {
            let p = System.alloc(l);
            if !p.is_null() {
                System.dealloc(p, l);
            }
        }
    }
    grew();
    AHEAD.store(false, Relaxed);
}

unsafe impl GlobalAlloc for GrowAhead {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        after_alloc();
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        after_alloc();
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        after_alloc();
        q
    }
}

#[global_allocator]
static MEMORY: GrowAhead = GrowAhead;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Date, js_name = now)]
    fn date_now() -> f64;
}

#[wasm_bindgen]
pub struct Core {
    brain: Brain,
}

#[wasm_bindgen]
impl Core {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Core {
        Core { brain: Brain::new() }
    }

    /// One call of the contract: `method` is its name, `args` a JSON array of its arguments.
    pub fn call(&mut self, method: &str, args: &str) -> String {
        // the brain has no clock here: the browser's (Unix milliseconds, a whole number)
        self.brain.call_at(method, args, date_now() as i64)
    }

    /// `readList`: the list text is passed as it is (it can be tens of megabytes).
    pub fn read_list(&mut self, action: &str, text: &str) -> String {
        self.brain.read_list(action, text)
    }

    /// `readEpisodes`: the provider's answer as it is.
    pub fn read_episodes(&mut self, id: &str, text: &str) -> String {
        self.brain.read_episodes(id, text)
    }

    /// `saveCatalogue`: the bytes to keep (empty when there is no catalogue).
    pub fn save_catalogue(&self) -> Vec<u8> {
        self.brain.save_catalogue()
    }

    /// `loadCatalogue`: the bytes become the brain's, and are freed as soon as they are read.
    pub fn load_catalogue(&mut self, bytes: Vec<u8>) -> String {
        self.brain.load_catalogue(bytes)
    }

    /// `loadDetails`, `detailsText`: what was looked up on this device, as it is.
    pub fn load_details(&mut self, text: &str) {
        self.brain.load_details(text);
    }
    pub fn details_text(&self) -> String {
        self.brain.details_text()
    }

    /// `readPiece`: a piece of a details file or of IMDb's.
    pub fn read_piece(&mut self, piece: &[u8]) -> String {
        self.brain.read_piece(piece)
    }

    /// For timing tests: the WebAssembly memory in megabytes and how often it has grown.
    pub fn memory_report(&self) -> String {
        json!({ "mb": (pages_now() * PAGE) as f64 / 1048576.0, "grows": GROWS.load(Relaxed) }).to_string()
    }
}

impl Default for Core {
    fn default() -> Self {
        Core::new()
    }
}
