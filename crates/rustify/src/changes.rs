//! Serialize dependent writes. Keep just the affected page Arcs for rollback.
use super::*;
use actions::{PlaylistPosition as Position, RootlistPosition as Root};
#[derive(Clone)]
pub enum Change {
    Like(Vec<Track>, bool),
    Save(LibraryItem, bool),
    Follow(String, bool),
    Pin(String, bool),
    Create(String, bool),
    Edit(String, String, String),
    Public(String, bool),
    Delete(String),
    Add(String, Vec<Track>),
    /// Rows of a playlist, by uid.
    Remove(String, Vec<String>),
    Move(String, String, Position),
    Place(String, Root),
}
use Change::*;
pub struct Undo {
    pages: Pages,
    keys: Vec<Route>,
    delete: Option<String>,
    message: &'static str,
    membership: Option<(String, bool)>,
    /// The songs whose heart changed, and what it is now.
    liked: Vec<(String, bool)>,
}
/// Items one request may name.
const BATCH: usize = 100;
fn uris(ts: &[Track]) -> Vec<String> {
    ts.iter().map(|t| t.uri.clone()).collect()
}
impl Change {
    fn message(&self) -> &'static str {
        match self {
            Like(_, true) => tr("Added to Liked Songs"),
            Like(_, false) => tr("Removed from Liked Songs"),
            Save(i, true) if i.kind == LibraryKind::Artist => tr("Following"),
            Save(i, false) if i.kind == LibraryKind::Artist => tr("Unfollowed"),
            Save(_, true) => tr("Saved to Your Library"),
            Save(_, false) => tr("Removed from Your Library"),
            Follow(_, true) => tr("Following"),
            Follow(_, false) => tr("Unfollowed"),
            Pin(_, true) => tr("Pinned"),
            Pin(_, false) => tr("Unpinned"),
            Create(_, true) => tr("Folder created"),
            Create(_, false) => tr("Playlist created"),
            Edit(..) => tr("Changes saved"),
            Public(_, true) => tr("Made public"),
            Public(_, false) => tr("Made private"),
            Delete(_) => tr("Removed from library"),
            Add(..) => tr("Added to playlist"),
            Remove(..) => tr("Removed from playlist"),
            Move(..) => tr("Track moved"),
            Place(..) => tr("Playlist moved"),
        }
    }
    async fn apply(self, j: &Jobs) -> Result<Option<String>, SpotifyError> {
        let a = &j.api;
        let user = &j.user;
        match self {
            Like(ts, on) => {
                for uris in uris(&ts).chunks(BATCH) {
                    if on {
                        actions::like_tracks(a, uris).await?
                    } else {
                        actions::unlike_tracks(a, uris).await?
                    }
                }
            }
            Save(i, on) => match (i.kind, on) {
                (LibraryKind::Playlist, true) => {
                    actions::add_to_rootlist(a, user, &[i.uri], Root::Top).await?
                }
                (LibraryKind::Playlist, false) => {
                    actions::remove_from_rootlist(a, user, &[i.uri]).await?
                }
                (_, true) => actions::add_to_library(a, &[i.uri], None).await?,
                (_, false) => actions::remove_from_library(a, &[i.uri]).await?,
            },
            Follow(u, true) => actions::follow_users(a, &[u]).await?,
            Follow(u, false) => actions::unfollow_users(a, &[u]).await?,
            Pin(u, true) => actions::pin_library_item(a, &u).await?,
            Pin(u, false) => actions::unpin_library_item(a, &u).await?,
            Create(name, true) => {
                actions::create_folder(a, user, &name, Root::Top).await?;
            }
            Create(name, false) => {
                return Ok(Some(
                    actions::create_playlist(a, user, &name, Root::Top).await?,
                ))
            }
            Edit(u, n, _) if u.contains(":folder:") => {
                actions::rename_folder(a, user, &u, &n).await?
            }
            Edit(u, n, d) => {
                actions::update_playlist_metadata(
                    a,
                    &u,
                    actions::PlaylistMetadataUpdate {
                        name: Some(&n),
                        description: (!d.is_empty()).then_some(d.as_str()),
                        clear_description: d.is_empty(),
                    },
                )
                .await?
            }
            Public(u, on) => actions::set_playlist_public(a, user, &u, on).await?,
            Delete(u) if u.contains(":folder:") => actions::delete_folder(a, user, &u).await?,
            Delete(u) => actions::delete_playlist(a, user, &u).await?,
            Add(u, ts) => {
                for uris in uris(&ts).chunks(BATCH) {
                    actions::add_to_playlist(a, &u, uris, Position::Bottom, None).await?
                }
            }
            Remove(u, ids) => {
                for ids in ids.chunks(BATCH) {
                    actions::remove_from_playlist(a, &u, ids).await?
                }
            }
            Move(u, id, pos) => actions::move_playlist_items(a, &u, &[id], pos).await?,
            Place(u, pos) => actions::move_in_rootlist(a, user, &[u], pos).await?,
        }
        Ok(None)
    }
    fn keys(&self) -> Vec<Route> {
        match self {
            Follow(u, _) => vec![Route::User(u.clone())],
            Like(..) => vec![Route::item(LIKED), Route::library()],
            Add(u, _) | Remove(u, _) | Move(u, ..) | Edit(u, ..) | Public(u, _)
                if !u.contains(":folder:") =>
            {
                vec![Route::item(u), Route::library()]
            }
            _ => vec![Route::library()],
        }
    }
    fn preview(&self, p: &mut Page, root: bool) {
        match p {
            Page::User(p) => {
                if let Follow(_, value) = self {
                    p.is_following = *value
                }
            }
            Page::Library(lib) => {
                let items = &mut lib.items;
                match self {
                    Save(i, true) if root => items.insert(0, LibraryItem { added_at: session::iso(session::now_ms()), ..i.clone() }),
                    Save(i, false) => items.retain(|x| x.uri != i.uri),
                    Delete(u) => items.retain(|x| x.uri != *u),
                    Create(n, f) if root => items.insert(
                        0,
                        LibraryItem {
                            name: n.clone(),
                            kind: if *f {
                                LibraryKind::Folder
                            } else {
                                LibraryKind::Playlist
                            },
                            subtitle: tr("Saving…").into(),
                            added_at: session::iso(session::now_ms()),
                            ..Default::default()
                        },
                    ),
                    Edit(u, n, _) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.name = n.clone()
                        }
                    }
                    Pin(u, val) => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *u) {
                            i.pinned = *val
                        }
                        items.sort_by_key(|x| !x.pinned)
                    }
                    Place(u, pos) => {
                        if let Some(i) = items.iter().position(|x| x.uri == *u) {
                            let x = items.remove(i);
                            match pos {
                                Root::Top if root => items.insert(0, x),
                                Root::Bottom if root => items.push(x),
                                _ => (),
                            }
                        }
                    }
                    _ => (),
                }
            }
            Page::List(l) => {
                match self {
                    Like(ts, true) => {
                        l.tracks.splice(0..0, ts.iter().cloned());
                        l.uids.splice(0..0, ts.iter().map(|_| String::new()));
                    }
                    Like(ts, false) => {
                        for t in ts {
                            if let Some(i) = l.tracks.iter().position(|x| x.uri == t.uri) {
                                l.tracks.remove(i);
                                if i < l.uids.len() {
                                    l.uids.remove(i);
                                }
                            }
                        }
                    }
                    Edit(_, n, d) => {
                        l.title = n.clone();
                        l.description = d.clone()
                    }
                    Add(_, ts) => {
                        l.tracks.extend(ts.iter().cloned());
                        l.uids.extend(ts.iter().map(|_| String::new()))
                    }
                    Remove(_, ids) if l.uids.len() == l.tracks.len() => {
                        let gone: HashSet<&String> = ids.iter().filter(|id| !id.is_empty()).collect();
                        let mut stays = l.uids.iter().map(|id| !gone.contains(id));
                        l.tracks.retain(|_| stays.next().unwrap_or(true));
                        l.uids.retain(|id| !gone.contains(id))
                    }
                    Move(_, id, pos)
                        if !id.is_empty() && l.uids.len() == l.tracks.len() =>
                    {
                        if let Some(i) = l.uids.iter().position(|x| x == id) {
                            let t = l.tracks.remove(i);
                            let uid = l.uids.remove(i);
                            let dest = match pos {
                                Position::Top => 0,
                                Position::Bottom => l.uids.len(),
                                Position::BeforeUid(k) => {
                                    l.uids.iter().position(|x| x == k).unwrap_or(i)
                                }
                                Position::AfterUid(k) => {
                                    l.uids.iter().position(|x| x == k).map_or(i, |j| j + 1)
                                }
                            };
                            l.tracks.insert(dest, t);
                            l.uids.insert(dest, uid)
                        }
                    }
                    _ => (),
                }
                l.total_tracks = l.tracks.len() as u64;
                l.total_ms = l.tracks.iter().map(|t| t.duration_ms).sum()
            }
            _ => (),
        }
    }
}
impl Desk {
    pub fn change(&mut self, ctx: &mut Context, c: Change) {
        if self.pending.is_some() {
            ctx.toast(Some(Icon::Clock), tr("Wait for the current edit to finish"));
            return;
        }
        let mut keys = c.keys();
        if !matches!(c, Like(..) | Follow(..) | Add(..) | Remove(..) | Move(..)) {
            keys.extend(
                self.pages
                    .keys()
                    .filter(|r| matches!(r,Route::Library(u) if !u.is_empty()))
                    .cloned(),
            );
        }
        let mut old = Pages::new();
        for r in &keys {
            self.loading.remove(r);
            if let Some(p) = self.pages.get_mut(r) {
                old.insert(r.clone(), p.clone());
                c.preview(Arc::make_mut(p), r == &Route::library())
            }
        }
        let mut liked = Vec::new();
        if let Like(ts, val) = &c {
            for t in ts {
                let changed = if *val { self.likes.insert(t.uri.clone()) } else { self.likes.remove(&t.uri) };
                if changed {
                    liked.push((t.uri.clone(), *val))
                }
            }
        }
        self.v.revision += 1;
        let membership = if let Save(i, value) = &c {
            Some((
                i.uri.clone(),
                self.v
                    .membership
                    .insert(i.uri.clone(), *value)
                    .unwrap_or(!value),
            ))
        } else {
            None
        };
        self.pending = Some(Undo {
            pages: old,
            keys,
            delete: if let Delete(u) = &c {
                Some(u.clone())
            } else {
                None
            },
            message: c.message(),
            membership,
            liked,
        });
        let j = self.jobs.clone();
        tokio::spawn(async move {
            let result = match tokio::time::timeout(Duration::from_secs(40), c.apply(&j)).await {
                Ok(Ok(new)) => Ok(new),
                _ => Err(tr("Couldn’t save changes. Refreshing from Spotify.")),
            };
            j.send(Event::Changed(result));
        });
    }
    pub fn finish_change(&mut self, ctx: &mut Context, res: Result<Option<String>, &'static str>) {
        let Some(undo) = self.pending.take() else {
            return;
        };
        let mut add_after: Option<(String, Arc<[Track]>)> = None;
        match res {
            Err(msg) => {
                self.v.create_add_tracks = None;
                if let Some((u, value)) = undo.membership {
                    self.v.membership.insert(u, value);
                }
                for (u, on) in undo.liked {
                    if on {
                        self.likes.remove(&u);
                    } else {
                        self.likes.insert(u);
                    }
                }
                self.pages.extend(undo.pages);
                if let Some(Page::List(l)) = self.pages.get(&Route::item(LIKED)).map(AsRef::as_ref)
                {
                    self.likes = l.tracks.iter().map(|t| t.uri.clone()).collect()
                }
                ctx.toast(Some(Icon::Warning), msg)
            }
            Ok(new) => {
                ctx.toast(Some(Icon::Check), undo.message);
                if let Some(u) = undo.delete {
                    self.pages.remove(&Route::item(&u));
                    self.pages.remove(&Route::Library(u.clone()));
                    if self.route.uri() == u {
                        self.go(Route::library())
                    }
                }
                if let Some(u) = new {
                    if let Some(tracks) = self.v.create_add_tracks.take() {
                        add_after = Some((u, tracks));
                    } else {
                        self.go(Route::item(&u))
                    }
                }
            }
        }
        for k in undo.keys {
            if k == Route::library() || self.pages.contains_key(&k) {
                self.reload(k)
            }
        }
        if let Some((u, tracks)) = add_after {
            self.change(ctx, Change::Add(u, tracks.to_vec()));
        }
    }
    pub fn like(&mut self, ctx: &mut Context, t: &Track) {
        if t.uri.starts_with("spotify:episode:") {
            self.change(
                ctx,
                Save(
                    LibraryItem {
                        uri: t.uri.clone(),
                        name: t.title.clone(),
                        art: t.art.clone(),
                        ..Default::default()
                    },
                    !self.saved(&t.uri),
                ),
            )
        } else if t.uri.starts_with("spotify:track:") {
            self.like_all(ctx, vec![t.clone()], !self.saved(&t.uri))
        }
    }
    /// Gives these songs a heart, or takes it away.
    pub fn like_all(&mut self, ctx: &mut Context, ts: Vec<Track>, on: bool) {
        if !self.pages.contains_key(&Route::item(LIKED)) {
            self.reload(Route::item(LIKED));
            ctx.toast(Some(Icon::Clock), tr("Refreshing Liked Songs"));
            return;
        }
        self.change(ctx, Like(ts, on))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_duplicates_uses_row_ids() {
        let t = Track {
            uri: "same".into(),
            ..Default::default()
        };
        let mut p = Page::List(PlaylistPage {
            tracks: vec![t.clone(), t.clone(), t],
            uids: vec!["a".into(), "b".into(), "c".into()],
            ..Default::default()
        });
        Move("p".into(), "a".into(), Position::AfterUid("b".into())).preview(&mut p, false);
        Remove("p".into(), vec!["c".into()]).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert_eq!(l.uids, ["b", "a"]);
        assert_eq!(l.total_tracks, 2);
    }
    #[test]
    fn many_songs_change_at_once() {
        let song = |uri: &str| Track { uri: uri.into(), duration_ms: 1000, ..Default::default() };
        let mut p = Page::List(PlaylistPage {
            tracks: ["1", "2", "1", "3"].map(song).into(),
            uids: ["a", "b", "c", ""].map(String::from).into(),
            ..Default::default()
        });
        let state = |p: &Page| {
            let Page::List(l) = p else { panic!() };
            assert_eq!((l.total_tracks, l.total_ms), (l.tracks.len() as u64, l.tracks.len() as u64 * 1000));
            (l.tracks.iter().map(|t| t.uri.clone()).collect::<Vec<_>>().concat(), l.uids.join(","))
        };
        // The row that is still being added has no uid, and stays.
        Remove("p".into(), vec!["c".into(), "b".into(), "".into()]).preview(&mut p, false);
        assert_eq!(state(&p), ("13".into(), "a,".into()));
        Add("p".into(), vec![song("4"), song("5")]).preview(&mut p, false);
        assert_eq!(state(&p), ("1345".into(), "a,,,".into()));
        Like(vec![song("6"), song("7")], true).preview(&mut p, false);
        assert_eq!(state(&p), ("671345".into(), ",,a,,,".into()));
        Like(vec![song("7"), song("4"), song("8")], false).preview(&mut p, false);
        assert_eq!(state(&p), ("6135".into(), ",a,,".into()));
    }
}
