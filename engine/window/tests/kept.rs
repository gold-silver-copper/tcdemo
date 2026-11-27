//! Kept files: `name value` lines, numbers that are numbers, files written
//! whole or not at all, and save slots (every file of a kind in one
//! folder).
// Tests may panic: that is how they fail.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use window::data::{Slot, Slots, TRIES, number, pairs, write_whole};

/// A kept file's lines are `name value`: the name its first word, the
/// value the rest, trimmed; blank lines and `#` comments are skipped.
#[test]
fn a_kept_files_lines_are_names_and_values() {
    let text = "music 0.6\n\n# a note\n  car   grip  \nname Fog Keep 2\nalone\n\tbind\tShift R\n";
    let got: Vec<(&str, &str)> = pairs(text).collect();
    assert_eq!(
        got,
        [
            ("music", "0.6"),
            ("car", "grip"),
            ("name", "Fog Keep 2"),
            ("alone", ""),
            ("bind", "Shift R"),
        ]
    );
    assert_eq!(pairs("").count(), 0);
}

/// A number is taken only when it is one, finite, within the range asked
/// for (both ends in it); NaN, the infinities, words and anything outside
/// are refused.
#[test]
fn a_number_is_taken_only_finite_and_in_range() {
    assert_eq!(number("0.25", 0.0..=1.0), Some(0.25));
    assert_eq!(number(" 1 ", 0.0..=1.0), Some(1.0));
    assert_eq!(number("0", 0.0..=1.0), Some(0.0));
    assert_eq!(number("-2.5e1", -30.0..=0.0), Some(-25.0));
    for bad in [
        "NaN", "nan", "inf", "-inf", "infinity", "1.0001", "-0.1", "", "half", "0,5",
    ] {
        assert_eq!(number(bad, 0.0..=1.0), None, "{bad:?}");
    }
}

/// A file written whole is all of what was written, its folder made; a
/// second write replaces it; nothing is left beside it.
#[test]
fn a_file_is_written_whole_and_nothing_is_left_beside_it() {
    let dir = Folder::new("whole");
    let path = dir.0.join("deep/er/settings.txt");
    write_whole(&path, b"music 0.6\n").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"music 0.6\n");
    write_whole(&path, b"music 0.2\n").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"music 0.2\n");
    let beside: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(beside, ["settings.txt"]);
    // Where it cannot be written, the error says so and nothing changes.
    let blocked = dir.0.join("deep/er/settings.txt/inside");
    assert!(write_whole(&blocked, b"x").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"music 0.2\n");
}

/// A folder of this test's own beside the test's build, gone when the test
/// ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("window-kept-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Folder(dir)
    }

    fn slots(&self) -> Slots {
        Slots::at(Some(self.0.join("songs")), "song")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join("songs").join(name)
    }

    /// Writes a file in the saves' folder by hand, last changed `age`
    /// seconds before a fixed day.
    fn put(&self, name: &str, text: &str, age: u64) {
        let path = self.file(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let when = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - age);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(when).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(slots: &[Slot]) -> Vec<&str> {
    slots.iter().map(|s| s.name.as_str()).collect()
}

/// With no folder there is nowhere to save, which the save says, and
/// nothing to list.
#[test]
fn slots_without_a_folder_save_nothing_and_list_nothing() {
    let slots = Slots::at(None, "song");
    let err = slots.save(|n| format!("fog {n}"), b"x").unwrap_err();
    assert!(err.contains("no data folder"), "{err}");
    assert!(slots.list().is_empty());
}

/// A save makes its folder, writes the bytes under the name made safe for
/// a file (lower case, words joined by `-`), and comes back as a slot that
/// reads what was written and shows the name's words.
#[test]
fn a_save_is_written_under_a_safe_name_and_reads_back() {
    let dir = Folder::new("save");
    let slots = dir.slots();
    assert!(
        slots.list().is_empty(),
        "a folder not made yet lists nothing"
    );

    let text = "tempo 96\nkey D dorian\n";
    let slot = slots
        .save(|n| format!("Fog Keep 4182 {}", n + 1), text.as_bytes())
        .unwrap();
    assert_eq!(slot.path, dir.file("fog-keep-4182-2.song"));
    assert_eq!(slot.name, "fog keep 4182 2");
    assert_eq!(slot.read().unwrap(), text);
    assert_eq!(std::fs::read(&slot.path).unwrap(), text.as_bytes());
    assert_eq!(slots.list(), [slot]);

    let odd = slots
        .save(|_| "  Übung: N°7 / (take_3)!  ".into(), b"")
        .unwrap();
    assert_eq!(odd.path, dir.file("bung-n-7-take-3.song"));
    assert_eq!(odd.read().unwrap(), "");
}

/// Each save takes the first free name of `name(1)`, `name(2)`, ...; a
/// file already there, by whatever hand, is never written over.
#[test]
fn a_save_takes_the_first_free_name_and_writes_over_nothing() {
    let dir = Folder::new("free");
    let slots = dir.slots();
    dir.put("fog-2.song", "mine, by hand", 0);
    let mut made = Vec::new();
    for i in 0..4 {
        let text = format!("save {i}");
        let slot = slots.save(|n| format!("Fog {n}"), text.as_bytes()).unwrap();
        assert_eq!(slot.read().unwrap(), text);
        made.push(slot.name);
    }
    assert_eq!(made, ["fog 1", "fog 3", "fog 4", "fog 5"]);
    assert_eq!(
        std::fs::read_to_string(dir.file("fog-2.song")).unwrap(),
        "mine, by hand"
    );
    assert_eq!(
        std::fs::read_to_string(dir.file("fog-1.song")).unwrap(),
        "save 0"
    );
    assert_eq!(slots.list().len(), 5);
}

/// A name that never changes is given up on after `TRIES` names, with an
/// error that says so; what is there stays as it was.
#[test]
fn a_save_gives_up_when_every_name_is_taken() {
    let dir = Folder::new("taken");
    let slots = dir.slots();
    let first = slots.save(|_| "Always".into(), b"the first").unwrap();
    let err = slots.save(|_| "Always".into(), b"the second").unwrap_err();
    assert!(
        err.contains(&TRIES.to_string()) && err.contains("Always"),
        "{err}"
    );
    assert_eq!(first.read().unwrap(), "the first");
    assert_eq!(slots.list(), [first]);
}

/// A save that cannot be made says where and why instead of panicking or
/// pretending: a folder that can't be a folder, a file with nowhere to go.
#[test]
fn a_save_that_cannot_be_made_says_where() {
    let dir = Folder::new("cannot");
    dir.put("in-the-way", "a file, not a folder", 0);
    let under_a_file = Slots::at(Some(dir.file("in-the-way").join("songs")), "song");
    let err = under_a_file.save(|n| format!("fog {n}"), b"x").unwrap_err();
    assert!(err.contains("in-the-way"), "{err}");
    assert!(under_a_file.list().is_empty());

    let no_such_place = Slots::at(Some(dir.0.join("songs")), "missing/song");
    let err = no_such_place
        .save(|n| format!("fog {n}"), b"x")
        .unwrap_err();
    assert!(err.contains("fog-1.missing"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.file("in-the-way")).unwrap(),
        "a file, not a folder"
    );
}

/// The list is every file of the kind in the folder, whatever its name
/// (a file put there by hand too) and nothing of another kind, the one
/// changed last first; files changed at the same moment go by name, the
/// later name first.
#[test]
fn saves_are_listed_newest_first_whatever_their_names() {
    let dir = Folder::new("list");
    dir.put("b-old.song", "", 300);
    dir.put("zz-older.song", "", 400);
    dir.put("My_Old Song.song", "by hand", 200);
    dir.put("a-new.song", "", 10);
    dir.put("twin-1.song", "", 100);
    dir.put("twin-2.song", "", 100);
    dir.put("notes.txt", "", 0);
    dir.put("song", "", 0);
    dir.put("a-new.song.bak", "", 0);
    let slots = dir.slots();
    let list = slots.list();
    assert_eq!(
        names(&list),
        [
            "a new",
            "twin 2",
            "twin 1",
            "My_Old Song",
            "b old",
            "zz older"
        ]
    );
    assert_eq!(list[3].path, dir.file("My_Old Song.song"));
    assert_eq!(list[3].read().unwrap(), "by hand");

    // A new save is the newest.
    let slot = slots.save(|n| format!("zz {n}"), b"now").unwrap();
    assert_eq!(slots.list().first(), Some(&slot));
    assert_eq!(slots.list().len(), 7);

    // A slot whose file is gone says which file.
    std::fs::remove_file(&slot.path).unwrap();
    let err = slot.read().unwrap_err();
    assert!(err.contains("zz-1.song"), "{err}");
    assert_eq!(slots.list().len(), 6);
}

/// Saves of another kind in the same folder are another list.
#[test]
fn each_kind_of_save_has_its_own_list() {
    let dir = Folder::new("kinds");
    let songs = dir.slots();
    let kits = Slots::at(Some(dir.0.join("songs")), "kit");
    let song = songs.save(|n| format!("one {n}"), b"a song").unwrap();
    let kit = kits.clone().save(|n| format!("one {n}"), b"a kit").unwrap();
    assert_eq!(songs.list(), [song]);
    assert_eq!(kit.read().unwrap(), "a kit");
    assert_eq!(kits.list(), [kit]);
}
