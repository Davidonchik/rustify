use super::*;

/// The same indices drive the table, Play and Shuffle. Never sort the cached
/// tracks themselves: a later batch still follows the previous release.
fn artist_order(tracks: &[Track], query: &str, sort: PlaylistSortSetting) -> Vec<usize> {
    let mut order = playlist_sort_order(tracks, sort);
    if sort.key == PlaylistSort::Custom && sort.desc {
        // Oldest first changes the order of records, not the sequence on each one.
        order.reverse();
        let album = |i: usize| tracks[i].album.as_ref().map(|a| a.uri.as_str()).filter(|u| !u.is_empty());
        for record in order.chunk_by_mut(|&a, &b| album(a).is_some() && album(a) == album(b)) {
            record.reverse()
        }
    }
    let q = query.trim().to_lowercase();
    if !q.is_empty() {
        let has = |s: &str| s.to_lowercase().contains(&q);
        order.retain(|&i| {
            let t = &tracks[i];
            has(&t.title) || has(&t.artist_names) || t.album.as_ref().is_some_and(|a| has(&a.name))
        })
    }
    order
}

impl Desk {
    fn artist_tools(&mut self, ui: &mut Ui) {
        use PlaylistSort::*;
        let keys = [Custom, Title, Artist, Album, Duration, Plays];
        let sort = &mut self.v.artist_sort;
        let labels = keys.map(|key| match key {
            Custom if sort.key == Custom && sort.desc => tr("Oldest first"),
            Custom => tr("Newest first"),
            _ => playlist_sort_label(key, false),
        });
        let mut pick = keys.iter().position(|&k| k == sort.key).unwrap_or(0);
        let w = ui.available_width();
        let need = ui.ctx.measure(labels[pick], ui.ctx.theme.body_size, Weight::Semibold).x.ceil() + 48.;
        let menu = (w - 42.).min(need.max(196.));
        let wide = w >= menu + 200.;
        let field = row(ui, 38.);
        let width = if wide { (w - menu - 54.).min(360.) } else { w };
        let r = ui.in_rect("artist-filter", sub(field, 0., 0., width, 38.), |ui| {
            ui.add(TextEdit::new(&mut self.v.artist_filter).search().hint(tr("Filter")).width(width))
        });
        self.v.editing |= r.focused;
        let line = if wide { field } else { ui.space(6.); row(ui, 38.) };
        let combo = sub(line, if wide { w - menu - 42. } else { 0. }, 0., menu, 38.);
        if ui.in_rect("artist-order", combo, |ui| ComboBox::new(&mut pick, &labels).width(menu).show(ui)) {
            *sort = PlaylistSortSetting::new(keys[pick])
        }
        let down = if sort.key == Custom { !sort.desc } else { sort.desc };
        let dir = rect(combo.right() + 6., combo.top(), 36., 36.);
        if icon(ui, "artist-direction", dir, if down { Icon::ArrowDown } else { Icon::ArrowUp }, if down { tr("Descending") } else { tr("Ascending") }, false) {
            sort.desc = !sort.desc
        }
    }

    pub(super) fn artist_songs(&mut self, ui: &mut Ui, songs: &ArtistSongs) {
        ui.spacing = 0.;
        let list = &songs.list;
        let (head, height, line) = self.small_head(ui, (&list.art, true, Icon::User), tr("All tracks"), &list.title, (30., 22.));
        ui.space(if css::spotify() { 28. } else { 18. });
        self.artist_tools(ui);
        ui.space(12.);

        // Holding the page during loading would force a copy of every track on each append.
        let page = self.pages.get(&self.route).filter(|_| songs.remaining == 0).cloned().map(Same);
        let key = (page, list.uri.clone(), list.tracks.len(), self.v.artist_filter.clone(), self.v.artist_sort);
        let order = remember(ui.ctx, Id::new("artist-track-order"), key, || artist_order(&list.tracks, &self.v.artist_filter, self.v.artist_sort));
        let count = i18n::tn("{count} song", "{count} songs", order.len() as u64);
        let facts = if css::spotify() { count } else { format!("{} · {count}", tr("All tracks")) };
        text(ui, sub(head, 0., line, head.width(), 22.), &facts, 14., Weight::Regular, MUTED);
        // A single song can play right away. Wait for the full queue before offering Play and Shuffle.
        let actions = sub(head, 0., height - 44., head.width(), 44.);
        if songs.remaining > 0 {
            sized_spinner(ui, vec2(actions.left() + 10., actions.center().y), 0.8, 8.);
            text(ui, sub(actions, 26., 0., actions.width() - 26., 44.), tr("Loading…"), 14., Weight::Regular, MUTED);
        } else if !order.is_empty() {
            self.artist_play(ui, actions, list, &order)
        }
        if order.is_empty() {
            if songs.remaining == 0 && !list.tracks.is_empty() {
                state(ui, Icon::Search, tr("No songs match the filter"), tr("Try part of a title or an artist"), None);
            } else if songs.remaining == 0 && !songs.cut {
                state(ui, Icon::Music, tr("No songs here yet"), tr("Check back later"), None);
            }
            return;
        }
        self.rows(ui, Rows {
            name: &list.title, uri: &list.uri, tracks: &list.tracks, order: Some(&order),
            own: None, added_by: None, limit: usize::MAX, art: ui.available_width() >= TIGHT,
        })
    }

    fn artist_play(&mut self, ui: &mut Ui, a: Rect, list: &PlaylistPage, order: &[usize]) {
        let on = self.audio.is_context_active(&list.uri) && self.audio.context_len == order.len()
            && order.get(self.audio.context_index).is_some_and(|&i| self.current(&list.tracks[i].uri));
        let start = play(ui, "artist-play", sub(a, 0., 0., 44., 44.), on && self.audio.is_playing(), on && self.audio.audio_loading);
        let shuffle = order.len() > 1 && icon(ui, "artist-shuffle", sub(a, 54., 0., 44., 44.), Icon::Shuffle, tr("Shuffle"), on && self.audio.shuffle);
        if start && on {
            self.toggle()
        } else if shuffle && on {
            self.set_shuffle_active(!self.audio.shuffle)
        } else if start || shuffle {
            let queue: Vec<_> = order.iter().map(|&i| list.tracks[i].clone()).collect();
            self.player.set_shuffle(shuffle);
            self.start(&list.title, &list.uri, &queue, if shuffle { ui.ctx.frame as usize % queue.len() } else { 0 })
        }
    }
}

#[test]
fn artist_search_keeps_the_selected_order_and_credits() {
    let song = |title: &str, by: &str, album: &str| Track {
        title: title.into(), artist_names: by.into(),
        album: Some(AlbumRef { uri: album.into(), name: album.into() }), ..Default::default()
    };
    let tracks = [song("Зима", "Анна", "Север"), song("Утро", "Анна, Юля", "Лето"), song("Вечер", "Анна", "Лето")];
    let by_title = PlaylistSortSetting::new(PlaylistSort::Title);
    assert_eq!(artist_order(&tracks, " леТО ", by_title), [2, 1]);
    assert_eq!(artist_order(&tracks, "Юля", by_title), [1]);
    assert_eq!(artist_order(&tracks, "зим", by_title), [0]);
    assert!(artist_order(&tracks, "нет", by_title).is_empty());
    assert_eq!(artist_order(&tracks, "", PlaylistSortSetting { desc: true, ..Default::default() }), [1, 2, 0]);
}
