//! Keep navigation history cheap. A route can outlive its downloaded page.
use super::*;

const HISTORY: usize = 100;
const CACHE_PAGES: usize = 24;
const CACHE_SEARCHES: usize = 6;
const CACHE_ROWS: usize = 6_000;

// A row owns strings, artists and artwork URLs. Count collections without
// walking or cloning their contents, even for very large playlists.
fn rows(page: &Page) -> usize {
    match page {
        Page::List(p) => p.tracks.len(),
        Page::Album(p) => p.tracks.len(),
        Page::Files(t) | Page::Show(_, t) => t.len(),
        Page::Library(p) => p.items.len(),
        Page::Artist(p) | Page::Records(p) => p.top_tracks.len(),
        Page::Browse(c) => c.len(),
        Page::Cards(p) => p.cards.len(),
        Page::Search(p) => {
            p.tracks.len()
                + p.albums.len()
                + p.artists.len()
                + p.playlists.len()
                + p.profiles.len()
                + p.podcasts.len()
                + p.audiobooks.len()
                + p.episodes.len()
                + p.authors.len()
        }
        _ => 0,
    }
}

fn distance(route: &Route, past: &[Route], forward: &[Route]) -> usize {
    let steps = |stack: &[Route]| {
        stack
            .iter()
            .rev()
            .position(|r| r == route)
            .unwrap_or(usize::MAX)
    };
    steps(past).min(steps(forward))
}

fn permanent(r: &Route) -> bool {
    matches!(
        r,
        Route::Profile | Route::Home(_) | Route::Library(_) | Route::Recents(0)
    ) || r.uri() == LIKED
}

fn trim(pages: &mut Pages, current: &Route, v: &View) {
    // Home preloads its facets. Local "Show all" pages have no remote
    // loader, so keep them while a history entry still points to them.
    let mut candidates = Vec::new();
    let mut obsolete = Vec::new();
    for (r, page) in pages.iter() {
        if r == current
            || permanent(r)
            || Some(r) == v.restore.as_ref()
            || Some(r) == v.pending_play.as_ref()
            || v.apple.wants.contains(r)
            || v.panel_pages.contains(&Id::new(r))
        {
            continue;
        }
        let rank = distance(r, &v.past, &v.forward);
        if matches!(r, Route::Cards(_)) {
            if rank == usize::MAX {
                obsolete.push(r.clone());
            }
            continue;
        }
        candidates.push((
            rank,
            r,
            rows(page),
            matches!(page.as_ref(), Page::Search(_)),
        ));
    }
    candidates.sort_unstable_by_key(|c| c.0);
    let (mut slots, mut queries, mut remaining) = (CACHE_PAGES, CACHE_SEARCHES, CACHE_ROWS);
    for (_, route, cost, search) in candidates {
        if slots == 0 || cost > remaining || (search && queries == 0) {
            obsolete.push(route.clone());
            continue;
        }
        slots -= 1;
        queries -= usize::from(search);
        remaining -= cost;
    }
    for route in obsolete {
        pages.remove(&route);
    }
}

impl Desk {
    pub(crate) fn remember_route(&mut self) {
        self.v.past.push(self.route.clone());
        if self.v.past.len() > HISTORY {
            self.v.past.remove(0);
        }
    }

    pub(crate) fn trim_pages(&mut self) {
        trim(&mut self.pages, &self.route, &self.v);
        let v = &mut self.v;
        let remembered =
            |r: &Route| *r == self.route || distance(r, &v.past, &v.forward) != usize::MAX;
        v.search_scroll.retain(|(r, _), _| remembered(r));
        v.search_errors
            .retain(|(r, _), _| self.pages.contains_key(r));
        v.library_plays.retain(|r, _| self.pages.contains_key(r));
        self.errors
            .retain(|r, _| !matches!(r, Route::Search(_)) || remembered(r));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_pages_are_bounded_on_both_sides_of_history() {
        let mut pages = Pages::new();
        let mut v = View::default();
        for i in 0..100 {
            let r = Route::Search(i.to_string());
            pages.insert(r.clone(), Arc::new(Page::Search(Default::default())));
            if i < 50 {
                v.past.push(r)
            } else {
                v.forward.push(r)
            }
        }
        let current = Route::Search("current".into());
        pages.insert(current.clone(), Arc::new(Page::Search(Default::default())));
        trim(&mut pages, &current, &v);
        assert_eq!(pages.len(), CACHE_SEARCHES + 1);
        assert!(pages.contains_key(&current));
        for stack in [&v.past, &v.forward] {
            assert_eq!(stack.len(), 50);
            assert!(pages.contains_key(stack.last().unwrap()));
            assert!(!pages.contains_key(&stack[0]));
        }
    }

    #[test]
    fn oversized_lists_are_kept_while_needed_and_local_cards_survive_back() {
        let mut pages = Pages::new();
        let mut v = View::default();
        let huge = Arc::new(Page::List(PlaylistPage {
            tracks: vec![Track::default(); CACHE_ROWS + 1],
            ..Default::default()
        }));
        let r = Route::item("playlist");
        let card = Route::Cards("local".into());
        pages.insert(r.clone(), huge.clone());
        pages.insert(Route::item(LIKED), huge);
        pages.insert(card.clone(), Arc::new(Page::Cards(CardPage::default())));
        v.past.push(card.clone());
        trim(&mut pages, &r, &v);
        assert!(pages.contains_key(&r));
        v.pending_play = Some(r.clone());
        trim(&mut pages, &Route::home(), &v);
        assert!(pages.contains_key(&r));
        v.pending_play = None;
        v.panel_pages.insert(Id::new(&r));
        trim(&mut pages, &Route::home(), &v);
        assert!(pages.contains_key(&r));
        v.panel_pages.clear();
        trim(&mut pages, &Route::home(), &v);
        assert!(!pages.contains_key(&r));
        assert!(pages.contains_key(&card));
        assert!(pages.contains_key(&Route::item(LIKED)));
        v.past.clear();
        trim(&mut pages, &Route::home(), &v);
        assert!(!pages.contains_key(&card));
    }
}
