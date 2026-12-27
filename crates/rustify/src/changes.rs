//! Serialize dependent writes. Keep just the affected page Arcs for rollback.
use super::*;
use actions::{PlaylistPosition as Position, RootlistPosition as Root};
#[derive(Clone)]
pub enum Change {
    Like(Track, bool),
    Save(LibraryItem, bool),
    Follow(String, bool),
    Pin(String, bool),
    Create(String, bool),
    Edit(String, String, String),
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
#[derive(Clone)]
pub struct WidgetUndoHook {
    pub client_id: u64,
    pub request_id: Option<String>,
    pub action: widget_ipc::ClientActionKind,
    pub chain_add: bool,
}
pub struct Undo {
    pages: Pages,
    keys: Vec<Route>,
    delete: Option<String>,
    message: &'static str,
    membership: Option<(String, bool)>,
    liked: Option<(String, bool)>,
    widget: Option<WidgetUndoHook>,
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
                    Like(t, true) => {
                        l.tracks.insert(0, t.clone());
                        l.uids.insert(0, String::new())
                    }
                    Like(t, false) => {
                        if let Some(i) = l.tracks.iter().position(|x| x.uri == t.uri) {
                            l.tracks.remove(i);
                            if i < l.uids.len() {
                                l.uids.remove(i);
                            }
                        }
                    }
                    Edit(_, n, d) => {
                        l.title = n.clone();
                        l.description = d.clone()
                    }
                    Add(_, ts) => {
                        for t in ts.iter() {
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
                                l.tracks.insert(dest, t);
                                l.uids.insert(dest, uid)
                            }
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
        let _ = self.change_inner(Some(ctx), c, None);
    }
    pub fn widget_change(&mut self, c: Change, hook: WidgetUndoHook) -> Result<(), &'static str> {
        self.change_inner(None, c, Some(hook))
    }
    fn change_inner(
        &mut self,
        ctx: Option<&mut Context>,
        c: Change,
        widget: Option<WidgetUndoHook>,
    ) -> Result<(), &'static str> {
        if self.pending.is_some() {
            let msg = tr("Wait for the current edit to finish");
            if let Some(ctx) = ctx {
                ctx.toast(Some(Icon::Clock), msg);
            }
            return Err(msg);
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
        let liked = if let Like(t, _) = &c {
            Some((t.uri.clone(), self.likes.contains(&t.uri)))
        } else {
            None
        };
        if let Like(t, val) = &c {
            if *val {
                self.likes.insert(t.uri.clone());
            } else {
                self.likes.remove(&t.uri);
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
            widget,
        });
        let j = self.jobs.clone();
        tokio::spawn(async move {
            let result = match tokio::time::timeout(Duration::from_secs(40), c.apply(&j)).await {
                Ok(Ok(new)) => Ok(new),
                _ => Err(tr("Couldn’t save changes. Refreshing from Spotify.")),
            };
            j.send(Event::Changed(result));
            crate::tray::wake();
        });
        Ok(())
    }
    pub fn finish_change(&mut self, ctx: &mut Context, res: Result<Option<String>, &'static str>) {
        self.finish_change_opt(Some(ctx), res)
    }
    pub fn finish_change_opt(
        &mut self,
        ctx: Option<&mut Context>,
        res: Result<Option<String>, &'static str>,
    ) {
        let Some(undo) = self.pending.take() else {
            return;
        };
        let from_widget = undo.widget.is_some();
        let mut add_after: Option<(String, Arc<[Track]>)> = None;
        let mut err_msg: Option<&'static str> = None;
        match res {
            Err(msg) => {
                err_msg = Some(msg);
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
                if let Some(c) = ctx {
                    if !from_widget {
                        c.toast(Some(Icon::Warning), msg);
                    }
                }
            }
            Ok(new) => {
                if let Some(c) = ctx {
                    if !from_widget {
                        c.toast(Some(Icon::Check), undo.message);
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
                    } else if !from_widget {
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
        if let Some(hook) = undo.widget {
            if let Some(msg) = err_msg {
                self.send_widget_action_result(hook.client_id, hook.request_id, hook.action, false, msg);
            } else if hook.chain_add {
                if let Some((u, tracks)) = add_after {
                    let next_hook = WidgetUndoHook {
                        chain_add: false,
                        ..hook
                    };
                    if let Err(msg) = self.widget_change(Change::Add(u, tracks), next_hook.clone()) {
                        self.send_widget_action_result(
                            next_hook.client_id,
                            next_hook.request_id,
                            next_hook.action,
                            false,
                            msg,
                        );
                    }
                } else {
                    self.send_widget_action_result(
                        hook.client_id,
                        hook.request_id,
                        hook.action,
                        true,
                        undo.message,
                    );
                }
            } else {
                let message = if hook.action == widget_ipc::ClientActionKind::CreatePlaylistWithTrack
                {
                    tr("Playlist created")
                } else {
                    undo.message
                };
                self.send_widget_action_result(
                    hook.client_id,
                    hook.request_id,
                    hook.action,
                    true,
                    message,
                );
            }
        } else if let Some((u, tracks)) = add_after {
            let _ = self.change_inner(None, Change::Add(u, tracks), None);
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
        Remove("p".into(), "c".into()).preview(&mut p, false);
        let Page::List(l) = p else { panic!() };
        assert_eq!(l.uids, ["b", "a"]);
        assert_eq!(l.total_tracks, 2);
    }
}
