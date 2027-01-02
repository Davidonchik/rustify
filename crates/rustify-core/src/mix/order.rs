//! Puts the songs of a list in an order in which each goes over well into the next.

use super::Tempo;
use super::dj::{Place, discord, place};

/// What the order goes by.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub tempo: Option<Tempo>,
    /// The main artist, or nothing.
    pub artist: String,
}

struct Known<'a> {
    /// Tempo in semitones, so that a difference is one of pitch as well. `None` when unknown.
    tempo: Option<f32>,
    key: Option<Place>,
    artist: &'a str,
}

/// How badly `b` follows `a`. The same the other way round.
fn cost(a: &Known, b: &Known) -> f32 {
    let artist = if !a.artist.is_empty() && a.artist == b.artist { 1.2 } else { 0. };
    let (Some(x), Some(y)) = (a.tempo, b.tempo) else { return 1.8 + artist };
    // Twice or half the tempo has the same beats, but feels different.
    let (apart, octave) = [0., 12., -12.].map(|k| (x - y + k, k)).into_iter().min_by(|a, b| a.0.abs().total_cmp(&b.0.abs())).unwrap();
    let folded = if octave == 0. { 0. } else { 0.25 };
    let far = apart.abs();
    artist + folded + if far <= 1. {
        // Their beats can be matched, and both keys are heard at once.
        0.4 * far + discord(a.key, b.key, apart)
    } else {
        1.6 + 0.25 * (far - 1.) + 0.3 * discord(a.key, b.key, 0.)
    }
}

/// The places of `items` in the new order. It begins with `first`.
pub fn arrange(items: &[Item], first: usize) -> Vec<usize> {
    let n = items.len();
    if n < 3 || first >= n {
        return (0..n).collect();
    }
    let known: Vec<Known> = items.iter().map(|i| Known {
        tempo: i.tempo.as_ref().filter(|t| t.bpm > 0.).map(|t| 12. * t.bpm.log2()),
        key: i.tempo.as_ref().and_then(|t| place(&t.key)),
        artist: &i.artist,
    }).collect();
    let cost = |a: usize, b: usize| cost(&known[a], &known[b]);
    // Always on to the nearest one. That leaves the hard ones for the end, which is put right below.
    let mut left: Vec<usize> = (0..n).filter(|i| *i != first).collect();
    let mut order = vec![first];
    while !left.is_empty() {
        let last = order[order.len() - 1];
        let next = (0..left.len()).map(|i| (i, cost(last, left[i]))).reduce(|a, b| if b.1 < a.1 { b } else { a }).unwrap().0;
        // Keeps the rest in the order of the list, which decides between equals.
        order.push(left.remove(next));
    }
    // A step from the last song on is free.
    let step = |order: &[usize], i: usize, j: usize| if j < n { cost(order[i], order[j]) } else { 0. };
    let rounds = (200_000_000 / (n * n)).clamp(1, 40);
    for _ in 0..rounds {
        let mut better = false;
        // Turns a part around.
        for i in 0..n - 2 {
            for j in i + 2..n {
                let gain = step(&order, i, i + 1) + step(&order, j, j + 1)
                    - cost(order[i], order[j]) - if j + 1 < n { cost(order[i + 1], order[j + 1]) } else { 0. };
                if gain > 1e-3 {
                    order[i + 1..=j].reverse();
                    better = true;
                }
            }
        }
        // Puts one song somewhere else.
        for i in 1..n {
            let song = order[i];
            let out = cost(order[i - 1], song) + step(&order, i, i + 1) - if i + 1 < n { cost(order[i - 1], order[i + 1]) } else { 0. };
            let found = (0..n).filter(|j| *j != i && *j != i - 1).map(|j| {
                let into = cost(order[j], song) + if j + 1 < n { cost(song, order[j + 1]) - cost(order[j], order[j + 1]) } else { 0. };
                (j, out - into)
            }).reduce(|a, b| if b.1 > a.1 { b } else { a });
            if let Some((j, gain)) = found.filter(|f| f.1 > 1e-3) {
                debug_assert!(gain > 0.);
                order.remove(i);
                order.insert(if j < i { j + 1 } else { j }, song);
                better = true;
            }
        }
        if !better {
            break;
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(n: usize, tempo: impl Fn(u32) -> f32) -> Vec<Item> {
        let mut seed = 11u32;
        let mut below = |n: u32| { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 12) % n };
        (0..n).map(|_| Item {
            tempo: Some(Tempo { bpm: tempo(below(1000)), key: format!("{}{}", 1 + below(12), ["A", "B"][below(2) as usize]), color: None }),
            artist: format!("artist {}", below(12)),
        }).collect()
    }
    fn beats_meet(items: &[Item], order: &[usize]) -> usize {
        let bpm = |i: usize| items[i].tempo.as_ref().unwrap().bpm;
        order.windows(2).filter(|w| [1., 2., 0.5].iter().any(|k| (12. * (bpm(w[0]) / bpm(w[1]) * k).log2()).abs() <= 1.)).count()
    }

    #[test]
    fn a_mixed_list_gets_songs_that_go_together() {
        let list = items(100, |n| 70. + n as f32 * 0.1);
        let order = arrange(&list, 7);
        let mut all = order.clone();
        all.sort();
        assert_eq!((order[0], all), (7, (0..100).collect()), "every song once");
        let own: Vec<usize> = (0..100).collect();
        let (before, after) = (beats_meet(&list, &own), beats_meet(&list, &order));
        assert!(before < 40 && after >= 95, "{before} -> {after} of 99");
        let artists = |o: &[usize]| o.windows(2).filter(|w| list[w[0]].artist == list[w[1]].artist).count();
        assert!(artists(&order) <= 2, "{}", artists(&order));
        // As they are heard, with the second one at the speed of the first where that can be done.
        let rub = |o: &[usize]| o.windows(2).filter(|w| {
            let [a, b] = [w[0], w[1]].map(|i| list[i].tempo.as_ref().unwrap());
            let apart = [1., 2., 0.5].map(|k| 12. * (a.bpm / b.bpm * k).log2()).into_iter().find(|x| x.abs() <= 1.).unwrap_or(0.);
            discord(place(&a.key), place(&b.key), apart) >= 0.5
        }).count();
        println!("beats {before} -> {after}, keys that rub {} -> {}, of 99", rub(&own), rub(&order));
        assert!(rub(&order) * 2 < rub(&own), "{} -> {}", rub(&own), rub(&order));
        assert_eq!(order, arrange(&list, 7), "the same every time");
    }

    #[test]
    fn one_far_off_song_does_not_stand_in_the_middle() {
        let song = |bpm| Item { tempo: Some(Tempo { bpm, key: "8A".into(), color: None }), artist: String::new() };
        let list = [120., 124., 97., 122., 126.].map(song);
        let order = arrange(&list, 0);
        assert_eq!(order[4], 2, "{order:?}");
    }

    #[test]
    fn lists_that_say_nothing_stay_as_they_are() {
        assert_eq!(arrange(&vec![Item::default(); 30], 0), (0..30).collect::<Vec<_>>());
        assert_eq!(arrange(&[], 0), Vec::<usize>::new());
        assert_eq!(arrange(&items(2, |_| 100.), 1), [0, 1]);
    }

    #[test]
    fn long_lists_are_done_in_time() {
        const LONG: usize = if cfg!(debug_assertions) { 600 } else { 3000 };
        let list = items(LONG, |n| 70. + n as f32 * 0.1);
        let start = std::time::Instant::now();
        let order = arrange(&list, 0);
        println!("{LONG} songs in {:?}", start.elapsed());
        assert!(order.len() == LONG && start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }
}
