//! The brain the Samsung TV and Android apps share. One [`Brain`] holds the open provider's
//! catalogue, watch state and settings in memory and answers every call of
//! `samsung/contract/brain.d.ts`.
//!
//! Each call answers with JSON:
//! `{ "ok": value, "saves": { "library"?: text, "settings"?: text, "matches"?: text } }` or
//! `{ "err": { "kind": …, "message": … } }`. Error texts never carry the login.

mod account;
mod ids;
mod state;
mod views;

use serde_json::{json, Value};

use state::{Fail, Out, State};

pub struct Brain {
    st: State,
}

fn arg(a: &Value, i: usize) -> &Value {
    a.get(i).unwrap_or(&Value::Null)
}
fn text(a: &Value, i: usize) -> &str {
    arg(a, i).as_str().unwrap_or("")
}
fn num(a: &Value, i: usize) -> f64 {
    arg(a, i).as_f64().unwrap_or(0.0)
}
fn whole(a: &Value, i: usize) -> i64 {
    num(a, i).floor() as i64
}
fn count(a: &Value, i: usize) -> usize {
    num(a, i).max(0.0).floor() as usize
}
fn flag(a: &Value, i: usize) -> bool {
    arg(a, i).as_bool().unwrap_or(false)
}

impl Brain {
    pub fn new() -> Brain {
        Brain { st: State::new() }
    }

    /// One call of the contract: `method` is its name, `args` a JSON array of its arguments.
    /// (On WebAssembly, where the brain has no clock, use [`Brain::call_at`].)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn call(&mut self, method: &str, args: &str) -> String {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        self.call_at(method, args, now)
    }

    /// [`Brain::call`] at `now` (Unix milliseconds).
    pub fn call_at(&mut self, method: &str, args: &str, now: i64) -> String {
        self.st.now = now;
        let a: Value = serde_json::from_str(args).unwrap_or(Value::Array(vec![]));
        let r = self.dispatch(method, &a);
        // a change the IPTViewer account syncs
        if r.is_ok() && SYNCED_CHANGES.contains(&method) {
            self.st.cloud.dirty = true;
        }
        self.answer(r)
    }

    /// `readList`: the list text is passed as it is (it can be tens of megabytes).
    pub fn read_list(&mut self, action: &str, text: &str) -> String {
        let r = self.st.read_list(action, text);
        self.answer(r)
    }

    /// `readEpisodes`: the provider's answer as it is.
    pub fn read_episodes(&mut self, id: &str, text: &str) -> String {
        let r = self.st.read_episodes(id, text);
        self.answer(r)
    }

    /// `saveCatalogue`: the bytes to keep (empty when there is no catalogue).
    pub fn save_catalogue(&self) -> Vec<u8> {
        self.st.save_catalogue().unwrap_or_default()
    }

    /// `loadCatalogue`: the bytes become the brain's, and are freed as soon as they are read.
    pub fn load_catalogue(&mut self, bytes: Vec<u8>) -> String {
        let r = self.st.load_catalogue(bytes);
        self.answer(r)
    }

    /// `loadDetails`: what was looked up on this device as it is ("" when nothing was). Given
    /// once, before the first catalogue, which it fills in.
    pub fn load_details(&mut self, text: &str) {
        self.st.load_details(text);
    }

    /// `detailsText`: what was looked up, to save (a few megabytes).
    pub fn details_text(&self) -> String {
        self.st.details_text()
    }

    /// `readPiece`: the next piece of the file `detailsOpen` named.
    pub fn read_piece(&mut self, piece: &[u8]) -> String {
        let r = self.st.read_piece(piece);
        self.answer(r)
    }

    fn answer(&mut self, r: Out) -> String {
        match r {
            Ok(v) => {
                let mut saves = serde_json::Map::new();
                if std::mem::take(&mut self.st.lib_changed) {
                    saves.insert("library".into(), json!(self.st.library_text()));
                }
                if std::mem::take(&mut self.st.settings_changed) {
                    saves.insert("settings".into(), json!(self.st.settings_text()));
                }
                if std::mem::take(&mut self.st.matches_changed) {
                    saves.insert("matches".into(), json!(self.st.matches_text()));
                }
                json!({ "ok": v, "saves": saves }).to_string()
            }
            Err(Fail { kind, message }) => {
                self.st.lib_changed = false;
                self.st.settings_changed = false;
                self.st.matches_changed = false;
                json!({ "err": { "kind": kind, "message": self.st.mask(&message) } }).to_string()
            }
        }
    }

    fn dispatch(&mut self, m: &str, a: &Value) -> Out {
        let st = &mut self.st;
        match m {
            // provider
            "setLogin" => st.set_login(arg(a, 0)),
            "clearLogin" => st.clear_login(),
            "requests" => st.requests(),
            // the caller adds `now` after the contract's arguments
            "readAccount" => st.read_account(text(a, 0), whole(a, 1), whole(a, 2)),
            "providerLine" => st.provider_line(arg(a, 0), whole(a, 1), whole(a, 2)),
            "hostOf" => Ok(json!(iptviewer_core::labels::host_of(text(a, 0)))),
            "mask" => Ok(json!(st.mask(text(a, 0)))),
            // labels
            "clockLabel" => Ok(json!(iptviewer_core::labels::clock_label(whole(a, 0) + whole(a, 1)))),
            "syncedLabel" => Ok(json!(iptviewer_core::labels::synced_label(whole(a, 0) + whole(a, 2), whole(a, 1) + whole(a, 2)))),
            // catalogue
            "buildCatalogue" => st.build_catalogue(whole(a, 0)),
            "summary" => st.summary(),
            "movedIds" => st.moved_ids(arg(a, 0)),
            // browsing
            "home" => st.home(whole(a, 0)),
            "liveCategories" => st.live_categories(arg(a, 0)),
            "channels" => st.channels(text(a, 0), arg(a, 1), count(a, 2), count(a, 3)),
            "channel" => st.channel(text(a, 0)),
            "filters" => st.filters(text(a, 0), arg(a, 1)),
            "filterValues" => st.filter_values(text(a, 0), text(a, 1), arg(a, 2)),
            "titles" => st.titles(text(a, 0), arg(a, 1), count(a, 2), count(a, 3)),
            "detail" => st.detail(text(a, 0), arg(a, 1).as_f64().map(|s| s.max(0.0) as u32)),
            "episodesRequest" => st.episodes_request(text(a, 0)),
            "myList" => st.my_list(),
            // search
            "search" => st.search(text(a, 0)),
            // not in the contract: asked for when idle after a catalogue is ready
            "warmSearch" => st.warm_search(),
            "suggestions" => Ok(json!(iptviewer_core::rules::suggestions(whole(a, 0) as i32))),
            // watch state
            "savePosition" => st.save_position(text(a, 0), num(a, 1), num(a, 2), num(a, 3)),
            "startPosition" => st.start_position(text(a, 0)),
            "progress" => st.progress(text(a, 0)),
            "nextEpisode" => st.next_episode(text(a, 0)),
            "removeFromContinue" => st.remove_from_continue(text(a, 0)),
            "watchedChannel" => st.watched_channel(text(a, 0), count(a, 1), num(a, 2)),
            "removeRecentChannel" => st.remove_recent_channel(text(a, 0)),
            "history" => st.history(),
            "clearHistory" => st.clear_history(),
            // My list and favourite channels
            "setInMyList" => st.set_in_list(text(a, 0), flag(a, 1), num(a, 2), false),
            "isInMyList" => st.is_in_list(text(a, 0), false),
            "setFavourite" => st.set_in_list(text(a, 0), flag(a, 1), num(a, 2), true),
            "isFavourite" => st.is_in_list(text(a, 0), true),
            "favouriteChannels" => st.favourite_channels(),
            // skip marks
            "marks" => st.marks(text(a, 0)),
            "setIntro" => st.set_intro(text(a, 0), num(a, 1), num(a, 2)),
            "setOutro" => st.set_outro(text(a, 0), num(a, 1)),
            "clearMarks" => st.clear_marks(text(a, 0)),
            "clearAllMarks" => st.clear_all_marks(),
            "skipOffer" => st.skip_offer(text(a, 0), num(a, 1), num(a, 2)),
            // posters
            "posterLookup" => st.poster_lookup(text(a, 0)),
            "posterFromAnswer" => st.poster_from_answer(text(a, 0), text(a, 1), text(a, 2)),
            // missing details and IMDb ratings
            "detailsDue" => st.details_due(text(a, 0), whole(a, 1), flag(a, 2)),
            "detailsBegin" => st.details_begin(text(a, 0), whole(a, 1), flag(a, 2)),
            "detailsQuestion" => st.details_question(),
            "detailsAnswer" => st.details_answer(arg(a, 0)),
            "detailsOpen" => st.details_open(text(a, 0)),
            "detailsClose" => st.details_close(),
            "detailsEnd" => st.details_end(whole(a, 0)),
            "detailsStop" => st.details_stop(),
            "detailsFill" => st.details_fill(),
            "detailsLines" => st.details_lines(text(a, 0)),
            "badges" => st.badges(arg(a, 0)),
            // settings (saved libraries are passed as their text)
            "settings" => st.settings(),
            "cycleSetting" => st.cycle_setting(text(a, 0)),
            "exportSettings" => st.export_settings(text(a, 0), arg(a, 1)),
            "previewImport" => st.preview_import(text(a, 0), text(a, 1), arg(a, 2)),
            "mergeImport" => st.merge_import(text(a, 0), text(a, 1), arg(a, 2)),
            // Live TV › Matches (the caller adds `now`; `days` is 7, or 3 on the TV)
            "loadMatches" => st.load_matches(arg(a, 0).as_str()),
            "matchesDue" => st.matches_due(whole(a, 0), whole(a, 1), flag(a, 2)),
            "matchesFromAnswer" => st.matches_from_answer(text(a, 0), arg(a, 1).as_str(), whole(a, 2)),
            "matchesView" => st.matches_view(text(a, 0), whole(a, 1), whole(a, 2)),
            "matchesLive" => st.matches_live(whole(a, 0)),
            "logoSteps" => st.logo_steps(text(a, 0), whole(a, 1), whole(a, 2), count(a, 3)),
            "logoFromAnswer" => st.logo_from_answer(arg(a, 0), arg(a, 1).as_str(), whole(a, 2)),
            // streams
            "liveUrl" => st.live_url(text(a, 0), count(a, 1)),
            "movieUrl" => st.movie_url(text(a, 0), count(a, 1)),
            "episodeUrl" => st.episode_url(text(a, 0)),
            // saving (the saved bytes are passed as their text, or null)
            "loadLibrary" => st.load_library(arg(a, 0).as_str()),
            "loadSettings" => st.load_settings(arg(a, 0).as_str()),
            // the IPTViewer account (not in the contract's first version: 2026-12-19)
            "accountEndpoints" => st.account_endpoints(arg(a, 0).as_str()),
            "accountCheck" => st.account_check(text(a, 0), text(a, 1)),
            "accountRequest" => st.account_request(text(a, 0), text(a, 1), text(a, 2)),
            "accountAnswer" => st.account_answer(text(a, 0), whole(a, 1).clamp(0, 999) as u16, text(a, 2)),
            "accountSet" => st.account_set(arg(a, 0)),
            "syncPending" => st.sync_pending(),
            "syncStart" => st.sync_start(arg(a, 0), arg(a, 1).as_str()),
            "syncAnswer" => st.sync_answer(whole(a, 0).clamp(0, 999) as u16, text(a, 1), arg(a, 2).as_str()),
            _ => Err(Fail { kind: "invalid", message: format!("Unknown call {m}") }),
        }
    }
}

/// The calls that change what the IPTViewer account syncs.
const SYNCED_CHANGES: [&str; 11] = ["savePosition", "removeFromContinue", "clearHistory", "setInMyList", "setFavourite", "setIntro", "setOutro", "clearMarks", "clearAllMarks", "cycleSetting", "mergeImport"];

impl Default for Brain {
    fn default() -> Self {
        Brain::new()
    }
}
