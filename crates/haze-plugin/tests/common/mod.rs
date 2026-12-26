//! What the CLAP and the VST3 host tests share: the allocation counter, a library of one tone
//! and the built plugin file.

use katana_core::patch::Patch;
use katana_core::{Library, Model};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Counting;
thread_local! {
    pub static WATCH: Cell<bool> = const { Cell::new(false) };
    pub static HEAP_CALLS: Cell<usize> = const { Cell::new(0) };
}
fn count() {
    let _ = WATCH.try_with(|w| {
        if w.get() {
            HEAP_CALLS.with(|c| c.set(c.get() + 1));
        }
    });
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count();
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count();
        System.realloc(p, l, n)
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

pub struct Fixture {
    _dir: PathBuf,
    /// the tone file of the preset in the test library
    pub tone: Vec<u8>,
}

/// A library of one tone, in a temp dir the plugin is pointed at.
pub fn library() -> &'static Fixture {
    static F: OnceLock<Fixture> = OnceLock::new();
    F.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(env!("CARGO_CRATE_NAME"));
        let root = dir.join("katana-studio");
        let _ = std::fs::remove_dir_all(&root);
        let mut lib = Library::open(&root).unwrap();
        let mut patch = Patch::new(Model::Mk2);
        patch.set_name("Plugin Test");
        // a second delay from the rack, placed by an order of its own
        let studio = serde_json::json!({
            "version": 2,
            "blocks": [{"id": 1, "kind": "delay", "model": 0, "enabled": true,
                        "values": [300, 40, 60]}],
            "order": {"pre": [], "a1": [], "loop": [], "a2": [], "b1": [], "b2": [], "main": [1]},
        });
        let studio = serde_json::from_value::<serde_json::Value>(studio).unwrap();
        let (id, _) = lib
            .add_with_studio(patch, "test", "", Some(studio))
            .unwrap();
        let tone = std::fs::read(root.join("tones").join(format!("{id}.json"))).unwrap();
        std::env::set_var("XDG_DATA_HOME", &dir);
        std::env::set_var("APPDATA", &dir);
        Fixture { _dir: dir, tone }
    })
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// The newest cdylib of this build. Cargo puts it next to the test binary (`deps/`), or, in its
/// newer layout, in `build/haze-plugin/<hash>/out/` beside the test's own directory.
fn built(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let dirs = |d: &std::path::Path| {
        let units = std::fs::read_dir(d).into_iter().flatten().flatten();
        units
            .map(|e| e.path().join("out").join(name))
            .collect::<Vec<_>>()
    };
    let beside = exe.parent().unwrap().join(name);
    let layout = exe.ancestors().nth(3).map(dirs).unwrap_or_default();
    std::iter::once(beside)
        .chain(layout)
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
        .unwrap_or_else(|| panic!("{name} not built near {exe:?}"))
}

/// `HAZE_PLUGIN` or the library file built next to this test.
pub fn plugin_file() -> PathBuf {
    std::env::var_os("HAZE_PLUGIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            built(&format!(
                "{}haze_plugin{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            ))
        })
}
