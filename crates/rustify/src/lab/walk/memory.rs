use super::*;
use windows::Win32::System::{
    ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
    Threading::GetCurrentProcess,
};

fn sample(w: &Walk, label: &str) {
    let d = w.desk_ref();
    let tracks: usize = d
        .pages
        .values()
        .map(|p| match p.as_ref() {
            Page::Search(s) => s.tracks.len(),
            _ => 0,
        })
        .sum();
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    m.cb = std::mem::size_of_val(&m) as u32;
    // SAFETY: the pseudo handle refers to this process. The extended counters
    // start with PROCESS_MEMORY_COUNTERS and cb covers the entire writable buffer.
    unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), std::ptr::addr_of_mut!(m).cast(), m.cb)
            .ok()
            .unwrap();
    }
    eprintln!(
        "{label}: pages={} search_tracks={tracks} working_set={:.1} MiB private_commit={:.1} MiB",
        d.pages.len(),
        m.WorkingSetSize as f64 / 1048576.,
        m.PrivateUsage as f64 / 1048576.
    );
}

/// Run alone with the offline fixture, so the counters only include this walk.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn memory_cycle() {
    let mut w = Walk::new((1434, 903)).await;
    w.desk().extra.snow = Some(false);
    w.frames(90);
    sample(&w, "home");
    w.desk().extra.snow = Some(true);
    w.frames(180);
    sample(&w, "snow");
    for pass in 1..=3 {
        w.go(Route::Settings).await;
        w.go(Route::item(BAD_HUGE)).await;
        w.go(Route::home()).await;
        sample(&w, &format!("navigation {pass}"));
    }
    // Feed the normal page completion path without waiting for a network
    // request. Each query owns its results, as an actual response would.
    let pool = fixture::all_tracks();
    assert!(!pool.is_empty());
    for i in 1..=120 {
        let query = format!("fixture query {i}");
        let route = Route::Search(query.clone());
        let page = Page::Search(SearchData {
            query,
            tracks: pool.iter().cycle().take(500).cloned().collect(),
            ..Default::default()
        });
        let d = w.desk();
        d.serial += 1;
        d.loading.insert(route.clone(), d.serial);
        d.go(route.clone());
        d.jobs
            .send(Event::Page(route.clone(), d.serial, Ok(Arc::new(page))));
        w.frames(1);
        assert!(w.desk_ref().pages.contains_key(&route));
        if i % 20 == 0 {
            sample(&w, &format!("queries {i}"));
        }
    }
    w.go(Route::home()).await;
    w.frames(120);
    sample(&w, "return");
    let d = w.desk_ref();
    assert_eq!(d.v.past.len(), 100);
    assert!(
        d.pages
            .keys()
            .filter(|r| matches!(r, Route::Search(_)))
            .count()
            <= 6
    );
    // Cross the eviction boundary. Both the reloaded page and the forward
    // stack must work even when their original results have gone away.
    for _ in 0..8 {
        w.desk().history_back();
        w.frames(1);
    }
    w.wait().await;
    let route = Route::Search("fixture query 113".into());
    assert_eq!(w.desk_ref().route, route);
    assert!(
        matches!(w.desk_ref().pages[&route].as_ref(), Page::Search(p) if p.query == "fixture query 113")
    );
    for _ in 0..8 {
        w.desk().history_forward();
        w.frames(1);
    }
    w.wait().await;
    assert_eq!(w.desk_ref().route, Route::home());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn minimized_window_drops_late_video_frames() {
    let mut w = Walk::new((1000, 720)).await;
    let frame = Arc::new(vec![128u8; 288 * 512 * 3 / 2]);
    let weak = Arc::downgrade(&frame);
    let desk = &mut w.app.0;
    desk.movie.frames.push(frame.clone());
    desk.jobs.send(Event::Movie(String::new(), 0, vec![frame]));
    desk.jobs.send(Event::Cache(Some(1234)));
    desk.release_videos(&mut w.host.ctx);
    desk.art.rest(&mut w.host.ctx);
    desk.drop_pictures();
    assert!(weak.upgrade().is_none());
    assert!(desk
        .waiting
        .iter()
        .any(|e| matches!(e, Event::Cache(Some(1234)))));
}
