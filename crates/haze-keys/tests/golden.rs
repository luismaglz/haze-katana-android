//! The window against pictures of itself. After a change that was meant:
//! `HAZE_KEYS_GOLDEN=1 cargo test -p haze-keys --test golden`, then look at the pictures.

use std::path::Path;
use std::process::Command;

/// name, page, scene, language
const SHOTS: [(&str, &str, &str, &str); 8] = [
    ("play", "0", "loop", "en"),
    ("play-pl", "0", "voice", "pl"),
    ("songs", "1", "start", "en"),
    ("learn", "2", "wait", "en"),
    ("learn-pl", "2", "hands", "pl"),
    ("result", "2", "pass", "pl"),
    ("settings", "3", "start", "pl"),
    ("scenes", "4", "scenes", "pl"),
];

fn read(path: &Path) -> (u32, u32, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut r = png::Decoder::new(file).read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let i = r.next_frame(&mut buf).unwrap();
    (i.width, i.height, buf)
}

#[test]
fn the_window_looks_as_it_did() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let write = std::env::var_os("HAZE_KEYS_GOLDEN").is_some();
    let dir = std::env::temp_dir().join(format!("haze-keys-golden-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bad = vec![];
    for (name, page, scene, lang) in SHOTS {
        let file = format!("{name}.png");
        let old = golden.join(&file);
        let new = if write { old.clone() } else { dir.join(&file) };
        let ok = Command::new(env!("CARGO_BIN_EXE_haze-keys"))
            .arg("--png")
            .arg(&new)
            .args(["--page", page, "--scene", scene, "--lang", lang])
            .args(["--size", "1120x700"])
            .status();
        assert!(ok.unwrap().success(), "{name}");
        if write {
            continue;
        }
        let (a, b) = (read(&old), read(&new));
        assert_eq!((a.0, a.1), (b.0, b.1), "{name}");
        // the last bit of a blend may differ between processors
        let far = |(x, y): (&[u8], &[u8])| x.iter().zip(y).any(|(x, y)| x.abs_diff(*y) > 12);
        let count = a.2.chunks(3).zip(b.2.chunks(3)).filter(|p| far(*p)).count();
        if count > 300 {
            bad.push(format!("{name}: {count} pixels"));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(bad.is_empty(), "{bad:#?}");
}
