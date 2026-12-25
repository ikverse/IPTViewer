//! The shapes `samsung/contract/brain.d.ts` names, built from the catalogue with the core's
//! rules, so the TV shows the PC's words in the PC's order.

use iptviewer_core::ratings::Rating;
use iptviewer_core::rules;
use iptviewer_core::tags::{caption, meta_line, tag_line};
use iptviewer_core::{Channel, Facet, Title};
use serde_json::{json, Value};

/// The IMDb rating and its votes as a tile's badge writes them ("8.8", "2.1M"); empty when the
/// title has none.
pub fn imdb(rating: Option<Rating>) -> (String, String) {
    rating.map(|r| (r.label(), r.votes_label())).unwrap_or_default()
}

/// A movie or series poster tile.
pub fn tile(id: String, t: &Title, series: bool, listed: bool, rating: Option<Rating>) -> Value {
    let (rating, votes) = imdb(rating);
    json!({
        "id": id,
        "kind": if series { "series" } else { "movie" },
        "title": t.title,
        "caption": caption(&t.tags),
        "colour": t.color,
        "poster": t.poster.trim(),
        "listed": listed,
        "imdb": rating,
        "votes": votes,
    })
}

/// "In my list" / "Add to my list".
pub fn list_label(listed: bool) -> &'static str {
    if listed { "In my list" } else { "Add to my list" }
}

/// The meta line and tag line joined: "2026 · FHD · Arabic · Egypt · Comedy".
pub fn meta_and_tags(t: &Title) -> String {
    [meta_line(&t.tags), tag_line(&t.tags)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// One banner movie on Home.
pub fn banner_movie(id: String, t: &Title, listed: bool) -> Value {
    json!({
        "id": id,
        "kicker": "Movie · Recently added",
        "title": t.title,
        "meta": meta_and_tags(t),
        "colour": t.color,
        "poster": t.poster.trim(),
        "listLabel": list_label(listed),
        "listed": listed,
    })
}

/// One row of the channel list.
pub fn channel_row(id: String, c: &Channel, fav: bool) -> Value {
    let labels = c.variants();
    json!({
        "id": id,
        "num": c.number,
        "name": c.name,
        "colour": c.color,
        "logo": c.logo.trim(),
        "fav": fav,
        "versions": c.versions.iter().map(|v| json!({ "label": v.label, "quality": v.quality })).collect::<Vec<_>>(),
        "versionsLine": rules::versions_line(&labels),
    })
}

/// A page of a longer list.
pub fn page(from: usize, items: Vec<Value>, total: usize) -> Value {
    json!({ "from": from, "items": items, "total": total })
}

/// The chosen filters (`{ "Language": "Arabic", "Year": "\u0001Other" }`) in the facets' order.
pub fn filters_of(v: &Value) -> Vec<(Facet, String)> {
    let Some(o) = v.as_object() else { return vec![] };
    let mut out: Vec<(Facet, String)> = o.iter().filter_map(|(k, v)| Some((Facet::from_name(k)?, v.as_str()?.to_string()))).collect();
    out.sort_by_key(|(f, _)| *f as usize);
    out
}
