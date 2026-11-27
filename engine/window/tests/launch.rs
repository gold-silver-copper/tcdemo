//! What `window::Launch` takes off a game's command line: `--seed N` and
//! `--script WxH`, everything else left to the game in order.
// Tests may panic: that is how they fail.
#![allow(clippy::panic, clippy::unwrap_used)]

use window::{Launch, Seeded};

fn parse(line: &str) -> Result<Launch, String> {
    Launch::parse(line.split_whitespace().map(String::from), Seeded::Yes)
}

/// A game with no seed refuses `--seed`, wherever it stands, rather than
/// take it and ignore it; everything else is as for any game.
#[test]
fn a_game_with_no_seed_refuses_one() {
    let unseeded =
        |line: &str| Launch::parse(line.split_whitespace().map(String::from), Seeded::No);
    for line in [
        "--seed 3",
        "--lap --seed 3",
        "--script 64x48 --seed 3 --lap",
        "--seed",
    ] {
        let e = unseeded(line)
            .err()
            .unwrap_or_else(|| panic!("{line} was taken"));
        assert!(e.contains("--seed"), "{line}: {e}");
    }
    let l = unseeded("--script 64x48 --lap").unwrap();
    assert_eq!(l.script, Some([64, 48]));
    assert_eq!(l.args, ["--lap"]);
    assert_eq!(l.seed::<u64>(), Ok(None));
}

/// The engine's flags come out wherever they stand; the game's arguments
/// stay, in their order.
#[test]
fn the_engines_flags_come_out_and_the_rest_stays_in_order() {
    let l = parse("--hour 9 --seed 42 --at 1,2 --script 1280x720 --lap").unwrap();
    assert_eq!(l.seed::<u64>(), Ok(Some(42)));
    assert_eq!(l.script, Some([1280, 720]));
    assert_eq!(l.args, ["--hour", "9", "--at", "1,2", "--lap"]);
    let none = parse("--lap").unwrap();
    assert_eq!(none.seed::<u32>(), Ok(None));
    assert_eq!(none.script, None);
    assert_eq!(parse("").unwrap(), Launch::default());
    // The last given wins, as a game's own flags do.
    assert_eq!(
        parse("--seed 1 --seed 2").unwrap().seed::<u64>(),
        Ok(Some(2))
    );
}

/// A flag without its value, or with one that is not one, is refused,
/// naming it.
#[test]
fn a_flag_without_a_good_value_is_refused() {
    for (line, says) in [
        ("--seed", "--seed"),
        ("--seed -3", "-3"),
        ("--seed 1.5", "1.5"),
        ("--seed x", "\"x\""),
        ("--script", "--script"),
        ("--script 1280", "1280"),
        ("--script 0x720", "0x720"),
        ("--script 1280x0", "1280x0"),
        ("--script x720", "x720"),
        ("--script 1280x720x2", "1280x720x2"),
        ("--script -1x2", "-1x2"),
    ] {
        let e = parse(line)
            .err()
            .unwrap_or_else(|| panic!("{line} was taken"));
        assert!(e.contains(says), "{line}: {e}");
    }
}

/// The seed is had in the game's own type, refused when it does not fit.
#[test]
fn the_seed_comes_in_the_games_own_type() {
    let big = parse("--seed 5000000000").unwrap();
    assert_eq!(big.seed::<u64>(), Ok(Some(5_000_000_000)));
    let e = big.seed::<u32>().unwrap_err();
    assert!(e.contains("5000000000"), "{e}");
    assert_eq!(
        parse("--seed 4294967295").unwrap().seed::<u32>(),
        Ok(Some(u32::MAX))
    );
    assert_eq!(
        parse("--seed 300").unwrap().seed::<u8>().map_err(drop),
        Err(())
    );
}
