//! The core search on its own thread. The index is built there after each sync; while the
//! viewer types, only the latest text is searched (older ones still waiting are skipped).

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use iptviewer_core::{Catalog, SearchContext, SearchIndex, SearchResult};
use iptviewer_ui::controller::Hits;

enum Ask {
    Catalog(Arc<Catalog>),
    Query(String, SearchContext),
}

pub struct Searcher {
    tx: Sender<Ask>,
}

impl Searcher {
    /// `done` is called on the search thread with each answer.
    pub fn new(done: Arc<dyn Fn(Hits) + Send + Sync>) -> Searcher {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new().name("search".into()).spawn(move || work(rx, &*done));
        Searcher { tx }
    }

    pub fn set_catalog(&self, cat: Arc<Catalog>) {
        let _ = self.tx.send(Ask::Catalog(cat));
    }

    pub fn query(&self, q: &str, ctx: SearchContext) {
        let _ = self.tx.send(Ask::Query(q.to_string(), ctx));
    }
}

fn work(rx: Receiver<Ask>, done: &(dyn Fn(Hits) + Send + Sync)) {
    let mut have: Option<(Arc<Catalog>, SearchIndex)> = None;
    while let Ok(first) = rx.recv() {
        // take everything waiting: catalogues in order, and only the last query
        let mut query = None;
        let mut next = Some(first);
        while let Some(a) = next.take() {
            match a {
                Ask::Catalog(c) => {
                    let idx = SearchIndex::new(&c);
                    have = Some((c, idx));
                }
                Ask::Query(q, ctx) => query = Some((q, ctx)),
            }
            next = rx.try_recv().ok();
        }
        let Some((q, ctx)) = query else { continue };
        let r = match &have {
            Some((c, idx)) => idx.search(c, &q, &ctx),
            None => SearchResult::default(),
        };
        done(hits(&q, &r));
    }
}

/// Core result (list positions) -> the screens' ids.
pub fn hits(q: &str, r: &SearchResult) -> Hits {
    Hits {
        q: q.to_string(),
        tags: r.tags.clone(),
        channels: r.channels.iter().map(|i| format!("st{i}")).collect(),
        movies: r.movies.iter().map(|i| format!("m{i}")).collect(),
        series: r.series.iter().map(|i| format!("s{i}")).collect(),
    }
}
