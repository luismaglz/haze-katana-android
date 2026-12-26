//! `cargo run -p psr-core --example inspect -- song.mid`: what psr-core makes of a file, and what
//! it says about a player who plays it perfectly, late, or with mistakes.

use psr_core::{Hand, Mode, Out, Player, Report, Setup, Song};
use std::sync::Arc;
use std::time::Instant;

/// Plays every note `late` seconds after its time; every `slip`-th one a semitone off.
fn simulate(song: &Arc<Song>, late: f64, slip: usize) -> Report {
    let setup = Setup {
        mode: Mode::Along,
        ..Setup::default()
    };
    let mut p = Player::new(song.clone(), setup);
    let (mut now, mut out) = (0.0, vec![]);
    for (i, n) in song.notes.iter().enumerate() {
        p.advance(n.start + late - now, &mut out);
        now = n.start + late;
        let off = slip > 0 && i % slip == slip - 1;
        p.press(n.key + off as u8, &mut out);
    }
    p.advance(song.length + 10.0, &mut out);
    out.into_iter()
        .find_map(|o| match o {
            Out::Pass(r) => Some(r),
            _ => None,
        })
        .expect("the song ended")
}

fn main() {
    let path = std::env::args().nth(1).expect("podaj plik .mid");
    let bytes = std::fs::read(&path).expect("nie da się odczytać pliku");
    let t = Instant::now();
    let song = match Song::from_midi(&bytes, &path) {
        Ok(s) => Arc::new(s),
        Err(e) => return eprintln!("{e}"),
    };
    let took = t.elapsed();
    let left = song.notes.iter().filter(|n| n.hand == Hand::Left).count();
    println!(
        "{}: {:.1} s, taktów {}, nut {} (lewa {left}, prawa {}), wczytane w {took:.1?}",
        song.title,
        song.length,
        song.bars.len(),
        song.notes.len(),
        song.notes.len() - left
    );
    for (name, late, slip) in [
        ("bezbłędnie", 0.0, 0),
        ("spóźniony o 0,1 s", 0.1, 0),
        ("co 5. nuta zła", 0.0, 5),
    ] {
        let r = simulate(&song, late, slip);
        println!(
            "{name}: {}% (trafione {}, pominięte {}, złe {}), odchyłka {:+.0} ms, najsłabsze takty {:?}",
            r.total.percent().unwrap_or(0),
            r.total.correct,
            r.total.missed,
            r.total.wrong,
            r.drift().unwrap_or(0.0) * 1000.0,
            r.weakest(3).iter().map(|b| b + 1).collect::<Vec<_>>()
        );
    }
}
