//! Serialize dependent writes. Keep just the affected page Arcs for rollback.
use super::*;
use std::hash::Hash;
use actions::{PlaylistPosition as Position, RootlistPosition as Root};
#[derive(Clone)]
pub enum Change {
    Like(Track, bool),
    Save(LibraryItem, bool),
    Follow(String, bool),
    Pin(String, bool),
    Create(String, bool),
    Edit {
        uri: String,
        name: Option<String>,
        description: Option<String>,
    },
    Public(String, bool),
    Delete(String),
    Add(String, Arc<[Track]>),
    Remove(String, String),
    Move(String, String, Position),
    Place(String, Root),
}
use Change::*;
/// Spotify takes no more songs for a playlist in one request.
const ADD_AT_ONCE: usize = 100;
pub struct Undo {
    pages: Pages,
    keys: Vec<Route>,
    delete: Option<String>,
    message: &'static str,
    membership: Option<(String, bool)>,
    liked: Option<(String, bool)>,
    /// The list that gets songs, and which.
    added: Option<(String, Arc<[Track]>)>,
}
impl Change {
    fn message(&self) -> &'static str {
        match self {
            Like(_, true) => tr("Added to Liked Songs"),
            Like(_, false) => tr("Removed from Liked Songs"),
            Save(i, true) if i.kind == LibraryKind::Artist => tr("Following|done"),
            Save(i, false) if i.kind == LibraryKind::Artist => tr("Unfollowed"),
            Save(_, true) => tr("Saved to Your Library"),
            Save(_, false) => tr("Removed from Your Library"),
            Follow(_, true) => tr("Following|done"),
            Follow(_, false) => tr("Unfollowed"),
            Pin(_, true) => tr("Pinned"),
            Pin(_, false) => tr("Unpinned"),
            Create(_, true) => tr("Folder created"),
            Create(_, false) => tr("Playlist created"),
            Edit { .. } => tr("Changes saved"),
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
            Like(t, true) => actions::like_tracks(a, &[t.uri]).await?,
            Like(t, false) => actions::unlike_tracks(a, &[t.uri]).await?,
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
            Edit { uri, name, description: _ } if uri.contains(":folder:") => {
                if let Some(name) = name.as_deref() {
                    actions::rename_folder(a, user, &uri, name).await?
                }
            }
            Edit { uri, name, description } => {
                let clear_description = description.as_deref() == Some("");
                actions::update_playlist_metadata(
                    a,
                    &uri,
                    actions::PlaylistMetadataUpdate {
                        name: name.as_deref(),
                        description: description.as_deref().filter(|d| !d.is_empty()),
                        clear_description,
                    },
                )
                .await?
            }
            Public(u, on) => actions::set_playlist_public(a, user, &u, on).await?,
            Delete(u) if u.contains(":folder:") => actions::delete_folder(a, user, &u).await?,
            Delete(u) => actions::delete_playlist(a, user, &u).await?,
            Add(u, ts) => {
                let uris: Vec<String> = ts.iter().map(|t| t.uri.clone()).collect();
                for part in uris.chunks(ADD_AT_ONCE) {
                    actions::add_to_playlist(a, &u, part, Position::Bottom, None).await?
                }
            }
            Remove(u, id) => actions::remove_from_playlist(a, &u, &[id]).await?,
            Move(u, id, pos) => actions::move_playlist_items(a, &u, &[id], pos).await?,
            Place(u, pos) => actions::move_in_rootlist(a, user, &[u], pos).await?,
        }
        Ok(None)
    }
    fn keys(&self) -> Vec<Route> {
        match self {
            Follow(u, _) => vec![Route::User(u.clone())],
            Like(..) => vec![Route::item(LIKED), Route::library()],
            Add(u, _) | Remove(u, _) | Move(u, ..) | Public(u, _)
                if !u.contains(":folder:") =>
            {
                vec![Route::item(u), Route::library()]
            }
            Edit { uri, .. } if !uri.contains(":folder:") => {
                vec![Route::item(uri), Route::library()]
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
                    Edit { uri, name: Some(n), .. } => {
                        if let Some(i) = items.iter_mut().find(|x| x.uri == *uri) {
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
                // Spotify also counts entries that the track list leaves out.
                let hidden = l.total_tracks.saturating_sub(l.tracks.len() as u64);
                match self {
                    Like(t, true) => {
                        if !l.added_by.is_empty() {
                            l.added_by.insert(0, PlaylistMember::default());
                        }
                        l.tracks.insert(0, t.clone());
                        l.uids.insert(0, String::new())
                    }
                    Like(t, false) => {
                        if let Some(i) = l.tracks.iter().position(|x| x.uri == t.uri) {
                            l.tracks.remove(i);
                            if i < l.added_by.len() {
                                l.added_by.remove(i);
                            }
                            if i < l.uids.len() {
                                l.uids.remove(i);
                            }
                        }
                    }
                    Edit { name, description, .. } => {
                        if let Some(name) = name {
                            l.title = name.clone();
                        }
                        if let Some(description) = description {
                            l.description = description.clone();
                        }
                    }
                    Add(_, ts) => {
                        for t in ts.iter() {
                            if !l.added_by.is_empty() {
                                l.added_by.push(PlaylistMember::default());
                            }
                            l.tracks.push(t.clone());
                            l.uids.push(String::new())
                        }
                    }
                    Remove(_, id) | Move(_, id, _)
                        if !id.is_empty() && l.uids.len() == l.tracks.len() =>
                    {
                        if let Some(i) = l.uids.iter().position(|x| x == id) {
                            let t = l.tracks.remove(i);
                            let uid = l.uids.remove(i);
                            let member = (i < l.added_by.len()).then(|| l.added_by.remove(i));
                            if let Move(_, _, pos) = self {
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
                                if let Some(member) = member {
                                    l.added_by.insert(dest.min(l.added_by.len()), member);
                                }
                                l.tracks.insert(dest, t);
                                l.uids.insert(dest, uid)
                            }
                        }
                    }
                    _ => (),
                }
                l.total_tracks = hidden.saturating_add(l.tracks.len() as u64);
                l.total_ms = l.tracks.iter().map(|t| t.duration_ms).sum()
            }
            _ => (),
        }
    }
}
/// Liked Songs have two links.
fn same_list(a: &str, b: &str) -> bool {
    a == b || pages::is_liked(a) && pages::is_liked(b)
}
/// Whether the listener can add songs to this playlist.
fn takes_songs(l: &PlaylistPage) -> bool {
    l.owner == "You" || l.members.iter().any(|m| m.name == "You")
}
/// A playlist that a suggestion of Smart Shuffle can join.
struct Joins {
    uri: String,
    name: String,
    /// It is being added.
    saving: bool,
}
fn supersede_shared_poll(sync: &mut SharedSync, keys: &[Route]) {
    if sync.in_flight.is_none() || sync.uri.is_empty() {
        return;
    }
    if keys.iter().any(|r| r.uri() == sync.uri) {
        sync.in_flight = None;
        sync.checked = Some(Instant::now());
    }
}
impl Desk {
    /// Where the song that plays can be added, if Smart Shuffle brought it. Liked Songs have the heart.
    fn joins(&self, t: &Track) -> Option<Joins> {
        let uri = &self.audio.context_uri;
        if !self.audio.is_suggested(&t.uri) || !uri.starts_with("spotify:playlist:") || pages::is_liked(uri) {
            return None;
        }
        let saving = self.pending.as_ref().and_then(|p| p.added.as_ref()).is_some_and(|(u, ts)| u == uri && ts.iter().any(|x| x.uri == t.uri));
        let name = match self.pages.get(&Route::item(uri)).map(AsRef::as_ref) {
            // It may have been added elsewhere in the meantime.
            Some(Page::List(l)) => (takes_songs(l) && (saving || l.tracks.iter().all(|x| x.uri != t.uri))).then_some(&l.title),
            _ => self.library().iter().find(|i| i.uri == *uri && i.subtitle == "You").map(|i| &i.name),
        }?;
        Some(Joins { uri: uri.clone(), name: item_title(uri, name).to_owned(), saving })
    }
    /// Whether [`Self::join_button`] draws anything.
    pub fn can_join(&self, t: &Track) -> bool {
        self.joins(t).is_some()
    }
    /// Adds a suggestion of Smart Shuffle to the playlist it was mixed into.
    pub fn join_button(&mut self, ui: &mut Ui, key: impl Hash, a: Rect, t: &Track) {
        let Some(Joins { uri, name, saving }) = self.joins(t) else { return };
        let i = if saving { Icon::ListCheck } else { Icon::ListPlus };
        let label = format!("{}  ·  {name}", tr("Add to playlist"));
        let pressed = if css::apple() {
            apple::glyph(ui, key, a.center(), 14., i, &label, 0.6, saving).clicked()
        } else {
            icon(ui, key, a, i, &label, saving)
        };
        if pressed && !saving {
            self.change(ui.ctx, Add(uri, [t.clone()].into()))
        }
    }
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
        supersede_shared_poll(&mut self.v.shared_sync, &keys);
        let mut old = Pages::new();
        for r in &keys {
            self.loading.remove(r);
            if let Some(p) = self.pages.get_mut(r) {
                old.insert(r.clone(), p.clone());
                c.preview(Arc::make_mut(p), r == &Route::library())
            }
        }
        let liked = if let Like(t, _) = &c {
            Some((t.uri.clone(), self.likes.contains(&t.uri)))
        } else {
            None
        };
        if let Like(t, val) = &c {
            // A read started before this edit cannot undo its preview.
            self.v.liked_sync.in_flight = None;
            if *val {
                self.likes.insert(t.uri.clone());
            } else {
                self.likes.remove(&t.uri);
            }
        }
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
        let added = match &c {
            Add(u, ts) => Some((u.clone(), ts.clone())),
            Like(t, true) => Some((LIKED.into(), Arc::from([t.clone()]))),
            _ => None,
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
            added,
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
                self.v.create_add_track = None;
                if let Some((u, value)) = undo.membership {
                    self.v.membership.insert(u, value);
                }
                if let Some((u, was)) = undo.liked {
                    if was {
                        self.likes.insert(u);
                    } else {
                        self.likes.remove(&u);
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
                if let Some((u, tracks)) = undo.added {
                    let playing = self.local.context_uri.clone();
                    if same_list(&u, &playing) {
                        for t in tracks.iter().filter(|t| self.local.is_suggested(&t.uri)) {
                            self.player.keep_suggestion(playing.clone(), t.uri.clone())
                        }
                    }
                }
                if let Some(u) = undo.delete {
                    self.pages.remove(&Route::item(&u));
                    self.pages.remove(&Route::Library(u.clone()));
                    if self.route.uri() == u {
                        self.go(Route::library())
                    }
                }
                if let Some(u) = new {
                    if let Some(tracks) = self.v.create_add_track.take() {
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
            self.change(ctx, Change::Add(u, tracks));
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
            if !self.pages.contains_key(&Route::item(LIKED)) {
                self.reload(Route::item(LIKED));
                ctx.toast(Some(Icon::Clock), tr("Refreshing Liked Songs"));
                return;
            }
            self.change(ctx, Like(t.clone(), !self.saved(&t.uri)))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn songs_go_to_own_and_shared_playlists() {
        let list = |owner: &str, members: &[&str]| PlaylistPage {
            owner: owner.into(),
            members: members.iter().map(|m| PlaylistMember { name: (*m).into(), ..Default::default() }).collect(),
            ..Default::default()
        };
        assert!(takes_songs(&list("You", &[])));
        assert!(takes_songs(&list("Anna", &["Anna", "You"])));
        assert!(!takes_songs(&list("Anna", &["Anna"])) && !takes_songs(&list("Spotify", &[])));
        assert!(same_list(LIKED, LIKED_SONGS_URI) && !same_list(LIKED, "spotify:playlist:a"));
    }
    #[test]
    fn editing_a_playlist_preserves_unlisted_entries() {
        let mut p = Page::List(PlaylistPage {
            tracks: vec![Track::default()],
            uids: vec!["a".into()],
            total_tracks: 2,
            ..Default::default()
        });
        Edit { uri: "p".into(), name: Some("New".into()), description: None }.preview(&mut p, false);
        assert!(matches!(&p, Page::List(l) if l.total_tracks == 2));
        Remove("p".into(), "a".into()).preview(&mut p, false);
        assert!(matches!(&p, Page::List(l) if l.total_tracks == 1));
    }

    #[test]
    fn local_edit_supersedes_a_stale_shared_poll() {
        let mut sync = SharedSync::default();
        sync.uri = "spotify:playlist:p".into();
        sync.in_flight = Some(7);
        supersede_shared_poll(&mut sync, &[Route::item("spotify:playlist:p"), Route::library()]);
        assert!(sync.in_flight.is_none());
        assert!(sync.checked.is_some());
        sync.in_flight = Some(8);
        supersede_shared_poll(&mut sync, &[Route::library()]);
        assert_eq!(sync.in_flight, Some(8));
    }

    #[test]
    fn moving_duplicates_uses_row_ids() {
        let t = Track {
            uri: "same".into(),
            ..Default::default()
        };
        let mut p = Page::List(PlaylistPage {
            tracks: vec![t.clone(), t.clone(), t],
            uids: vec!["a".into(), "b".into(), "c".into()],
            added_by: ["A", "B", "C"].map(|name| PlaylistMember {
                name: name.into(),
                ..Default::default()
            }).to_vec(),
            ..Default::default()
        });
        Move("p".into(), "a".into(), Position::AfterUid("b".into())).preview(&mut p, false);
        Remove("p".into(), "c".into()).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert_eq!(l.uids, ["b", "a"]);
        assert_eq!(l.added_by.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        assert_eq!(l.total_tracks, 2);
    }
}
