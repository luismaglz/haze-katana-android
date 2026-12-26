//! The `.haze` preset file: a whole preset, with everything PC mode adds to the KATANA patch.
//!
//! A `.tsl` holds what the amp can store. The rack, the cabinet and its microphones, the room, the
//! second amp and the order of the chain have no place in it. A `.haze` file is JSON with the patch
//! blocks as in a library file and that PC document beside them.
//!
//! Impulse responses and captures are named, not enclosed: most packs forbid passing them on.
//! Only file names are written, no folders, and only file names are taken when reading.

use crate::library::Tone;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;

pub const EXTENSION: &str = "haze";
const FORMAT: &str = "haze-preset";
const VERSION: u32 = 1;
/// More than a large library exports; a file above it is not one of ours.
pub const MAX_BYTES: u64 = 64 << 20;

#[derive(Serialize, Deserialize)]
struct File<T> {
    format: String,
    version: u32,
    name: String,
    presets: Vec<T>,
}

#[derive(Debug)]
pub struct Presets {
    pub name: String,
    pub tones: Vec<Tone>,
}

/// A file a preset plays: ("ir" or "nam", file name).
pub type Asset = (String, String);

/// Calls `f` for every file named in the PC document.
fn each_asset(v: &mut Value, f: &mut impl FnMut(&str, &mut String)) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                match v {
                    Value::String(s) if k == "ir" || k == "nam" => f(k, s),
                    _ => each_asset(v, f),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| each_asset(v, f)),
        _ => {}
    }
}

/// The name without its folders, of either system.
fn file_name(s: &str) -> String {
    match s.rsplit(['/', '\\']).next() {
        Some("." | "..") | None => String::new(),
        Some(n) => n.to_string(),
    }
}

fn strip_folders(t: &mut Tone) {
    if let Some(doc) = &mut t.studio {
        each_asset(doc, &mut |_, s| *s = file_name(s));
    }
}

/// The files the presets need, each once.
pub fn assets<'a>(tones: impl IntoIterator<Item = &'a Tone>) -> Vec<Asset> {
    let mut out = Vec::new();
    for t in tones {
        if let Some(mut doc) = t.studio.clone() {
            each_asset(&mut doc, &mut |k, s| {
                let a = (k.to_string(), s.clone());
                if !s.is_empty() && !out.contains(&a) {
                    out.push(a);
                }
            });
        }
    }
    out
}

pub fn write(name: &str, tones: &[&Tone]) -> io::Result<Vec<u8>> {
    let presets = tones
        .iter()
        .map(|t| {
            let mut t = (*t).clone();
            strip_folders(&mut t);
            t
        })
        .collect();
    Ok(serde_json::to_vec_pretty(&File {
        format: FORMAT.into(),
        version: VERSION,
        name: name.into(),
        presets,
    })?)
}

pub fn parse(bytes: &[u8]) -> Result<Presets, String> {
    // the head first: a newer version may hold presets this one cannot read
    let head: File<Value> =
        serde_json::from_slice(bytes).map_err(|e| format!("not a .haze preset file: {e}"))?;
    if head.format != FORMAT {
        return Err("not a .haze preset file".into());
    }
    if head.version > VERSION {
        return Err(format!(
            "made by a newer Haze (format {}), update to open it",
            head.version
        ));
    }
    let mut tones = Vec::new();
    for (i, v) in head.presets.into_iter().enumerate() {
        let mut t: Tone =
            serde_json::from_value(v).map_err(|e| format!("preset {} is damaged: {e}", i + 1))?;
        t.load_patch();
        strip_folders(&mut t);
        tones.push(t);
    }
    Ok(Presets {
        name: head.name,
        tones,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Library, Patch};
    use serde_json::json;

    fn library(tag: &str) -> Library {
        let dir = std::env::temp_dir().join(format!("haze-preset-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Library::open(dir).unwrap()
    }

    fn doc(ir: &str) -> Value {
        json!({"version": 2, "blocks": [{"id": 1}], "ir": ir, "cab": {"ir": "b.wav", "mix": {}},
               "dual": {"nam": "C:\\me\\amp.nam", "ir": "../../x.wav"}})
    }

    #[test]
    fn a_preset_comes_back_whole_and_without_folders() {
        let mut a = library("a");
        let mut p = Patch::default();
        p.set_name("Riff");
        let (id, _) = a
            .add_with_studio(p, "", "memo", Some(doc("/home/me/irs/a.wav")))
            .unwrap();
        a.update_tone(&id, |t| t.tags = vec!["lead".into()])
            .unwrap();
        let path = a.root().join("riff.haze");
        a.export_haze("Riff", &[id.clone()], &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("/home/me") && !text.contains("C:\\\\me"),
            "{text}"
        );

        let mut b = library("b");
        // the same patch without PC data is another preset, not a duplicate
        b.add_patch(a.tone(&id).unwrap().patch.clone(), "", "")
            .unwrap();
        let (r, assets) = b.import_haze_file(&path).unwrap();
        assert_eq!((r.new_tones, r.duplicates, r.setlists), (1, 0, 0));
        let names: Vec<&str> = assets.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names.len(), 4, "{names:?}");
        for n in ["a.wav", "b.wav", "amp.nam", "x.wav"] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        let t = b.tones.iter().find(|t| t.studio.is_some()).unwrap();
        assert_eq!((t.name.as_str(), t.memo.as_str()), ("Riff", "memo"));
        assert_eq!(t.tags, ["lead"]);
        assert_eq!(
            t.patch.content_hash(),
            a.tone(&id).unwrap().patch.content_hash()
        );
        assert_eq!(t.studio.as_ref().unwrap()["ir"], "a.wav");
        // a second time adds nothing
        let (r, _) = b.import_haze_file(&path).unwrap();
        assert_eq!((r.new_tones, r.duplicates), (0, 1));
        // and it is on the disk
        assert_eq!(Library::open(b.root()).unwrap().tones.len(), 2);
        for l in [a, b] {
            std::fs::remove_dir_all(l.root()).unwrap();
        }
    }

    #[test]
    fn strangers_are_refused() {
        for (text, want) in [
            ("nonsense", "not a .haze"),
            (
                r#"{"format":"x","version":1,"name":"","presets":[]}"#,
                "not a .haze",
            ),
            (
                r#"{"format":"haze-preset","version":9,"name":"","presets":[{"future":1}]}"#,
                "newer Haze",
            ),
            (
                r#"{"format":"haze-preset","version":1,"name":"","presets":[{"id":1}]}"#,
                "preset 1 is damaged",
            ),
        ] {
            let e = parse(text.as_bytes()).unwrap_err();
            assert!(e.contains(want), "{e}");
        }
    }
}
