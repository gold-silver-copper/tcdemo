//! What `Rng`, `mix` and `next_seed` promise, checked over many seeds. Every
//! count here is fixed, so a run is the same every time.

use seed::{Rng, cell, cell3, from_text, mix, next_seed, unit};

/// Seeds of every size: small ones, the ends of the range, and scattered
/// ones.
fn seeds() -> impl Iterator<Item = u64> {
    let ends = [
        0,
        1,
        2,
        3,
        999_999,
        1_000_000,
        u64::from(u32::MAX),
        u64::MAX - 1,
        u64::MAX,
    ];
    ends.into_iter().chain((0..200).map(|i| mix(0xD1CE, i)))
}

/// SplitMix64's finish, written out here: what `mix(0, n)` is of `n` plus
/// the golden ratio's odd constant.
fn splitmix(n: u64) -> u64 {
    let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A generator starts from its seed stirred (SplitMix64's finish), so a
/// seed's first draw is the xorshift step of that; seed 0 is a seed like
/// any other (it used to start at 1 and draw 0.0 first).
#[test]
fn a_generator_starts_from_its_seed_stirred() {
    for seed in seeds() {
        assert_eq!(
            Rng::new(seed).next_u64(),
            xorshift(splitmix(seed)),
            "seed {seed}"
        );
    }
    assert!(Rng::new(0).unit() > 0.01);
}

/// The one pinned vector of this crate. Worlds and songs are to be the
/// same on every machine (owner decision D9), so the numbers a seed makes
/// are a contract. These were worked out outside the crate (in Python,
/// from the rules alone): seed 1's first three draws ("SplitMix64's finish
/// of the seed, then xorshift 13, 7, 17"), one cell's hash ("`mix` of the
/// seed and the salt, then of the column, then of the row") and one
/// text's seed ("FNV-1a, then SplitMix64's finish"). It guards that
/// identity only. It was pinned again, once, when `Rng::new` began to stir
/// its seed (owner decision D1); it is not a reason to refuse an
/// improvement, and no other test may pin the generator's output.
#[test]
fn seed_one_draws_the_numbers_every_world_is_made_with() {
    let mut r = Rng::new(1);
    let first: Vec<u64> = (0..3).map(|_| r.next_u64()).collect();
    assert_eq!(
        first,
        [
            0x7274_658b_cb6f_4838,
            0xd287_4a86_df7c_98a8,
            0x4737_03a9_09c3_4b99
        ]
    );
    assert_eq!(
        Rng::new(1).below(10),
        (0x7274_658b_cb6f_4838_u64 % 10) as usize
    );
    assert_eq!(cell(1, 2, 3, -4), 0xb4ff_486f_b55a_ac10);
    assert_eq!(from_text(""), 0xc381_7c01_6ba4_ff30);
    assert_eq!(from_text("gameta"), 0x3cb7_4ebc_3afd_81c1);
}

/// Seeds next to each other draw differently from their first draw on.
#[test]
fn neighbouring_seeds_draw_differently() {
    let mut firsts: Vec<u64> = (0..10_000u64)
        .map(|seed| Rng::new(seed).next_u64())
        .collect();
    firsts.sort_unstable();
    firsts.dedup();
    assert_eq!(firsts.len(), 10_000);
}

/// One step of xorshift64 with shifts 13, 7 and 17, written out here.
fn xorshift(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Every draw is the xorshift step of the one before it (so a seed's draws
/// are one fixed sequence), a copy goes on as its original does, and no
/// seed makes a generator that is stuck (xorshift's one fixed point is 0,
/// which no seed may reach).
#[test]
fn every_draw_is_the_step_of_the_one_before_and_none_is_stuck() {
    for seed in seeds() {
        let mut a = Rng::new(seed);
        let first: Vec<u64> = (0..16).map(|_| a.next_u64()).collect();
        for pair in first.windows(2) {
            if let [before, after] = pair {
                assert_eq!(*after, xorshift(*before), "seed {seed}");
            }
        }
        assert!(
            first.iter().all(|v| *v != 0),
            "seed {seed} drew 0: {first:?}"
        );
        let mut seen = first.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 16, "seed {seed} repeats within 16 draws");
        let last = first.last().copied().unwrap_or(0);
        let mut copy = a;
        assert_eq!(
            copy.next_u64(),
            xorshift(last),
            "seed {seed}: a copy goes on from the same place"
        );
        assert_eq!(
            a.next_u64(),
            xorshift(last),
            "seed {seed}: and leaves its original there"
        );
    }
}

/// Every draw is inside the range its method names, for every seed: `unit`
/// in 0..1, `bipolar` in -1..1, `range` in `lo..hi` (never `hi` itself,
/// however narrow the range or large its ends), `below` under `n`.
#[test]
fn draws_stay_in_their_ranges() {
    let ranges = [
        (0.0f32, 1.0f32),
        (-3.5, 2.25),
        (1000.0, 1001.0),
        (16_777_215.0, 16_777_216.0),
        (-1.0e30, 1.0e30),
        (1.0e-30, 2.0e-30),
        (5.0, 5.000_000_5),
    ];
    for seed in seeds() {
        let mut r = Rng::new(seed);
        for _ in 0..2_000 {
            let u = r.unit();
            assert!((0.0..1.0).contains(&u), "unit {u}, seed {seed}");
            let b = r.bipolar();
            assert!((-1.0..1.0).contains(&b), "bipolar {b}, seed {seed}");
            for (lo, hi) in ranges {
                let v = r.range(lo, hi);
                assert!(
                    (lo..hi).contains(&v),
                    "range({lo}, {hi}) gave {v}, seed {seed}"
                );
            }
            for n in [1usize, 2, 7, 1 << 20, usize::MAX] {
                assert!(r.below(n) < n);
            }
            assert_eq!(r.below(0), 0);
        }
    }
}

/// A range with nothing in it gives its low end, and never a NaN from
/// numbers that are numbers.
#[test]
fn an_empty_range_gives_its_low_end() {
    let mut r = Rng::new(9);
    for _ in 0..100 {
        assert_eq!(r.range(2.5, 2.5), 2.5);
        assert_eq!(r.range(0.0, 0.0), 0.0);
        assert!(r.range(-f32::MAX, f32::MAX).is_finite());
    }
}

/// `unit` is uniform: over many draws from many seeds each sixteenth of
/// 0..1 gets its share to within a tenth, and the mean is a half.
#[test]
fn unit_is_uniform() {
    let mut bins = [0u32; 16];
    let mut sum = 0.0f64;
    let draws = 1_000 * 209;
    for seed in seeds() {
        let mut r = Rng::new(seed);
        for _ in 0..1_000 {
            let u = r.unit();
            sum += f64::from(u);
            if let Some(bin) = bins.get_mut((u * 16.0) as usize) {
                *bin += 1;
            }
        }
    }
    let mean = sum / f64::from(draws);
    assert!((mean - 0.5).abs() < 0.005, "mean {mean}");
    let share = draws / 16;
    for (i, n) in bins.iter().enumerate() {
        assert!(
            n.abs_diff(share) < share / 10,
            "sixteenth {i} got {n} of {share}"
        );
    }
}

/// `below` reaches every number under `n`, each about as often as the others.
#[test]
fn below_is_even() {
    for n in [2usize, 3, 7, 10, 64] {
        let mut counts = vec![0u32; n];
        let mut r = Rng::new(n as u64 + 17);
        let draws = 4_000 * n as u32;
        for _ in 0..draws {
            if let Some(c) = counts.get_mut(r.below(n)) {
                *c += 1;
            }
        }
        for (i, c) in counts.iter().enumerate() {
            assert!(
                c.abs_diff(4_000) < 400,
                "below({n}) gave {i} {c} times of 4000"
            );
        }
    }
}

/// `chance(p)` is true about `p` of the time; never for 0, a negative `p`
/// or NaN, always for 1 and over.
#[test]
fn chance_follows_its_probability() {
    let mut r = Rng::new(31);
    for _ in 0..1_000 {
        assert!(!r.chance(0.0));
        assert!(!r.chance(-1.0));
        assert!(!r.chance(f32::NAN));
        assert!(r.chance(1.0));
        assert!(r.chance(f32::INFINITY));
    }
    for p in [0.1f32, 0.5, 0.9] {
        let hits = (0..20_000).filter(|_| r.chance(p)).count() as f32;
        let share = hits / 20_000.0;
        assert!(
            (share - p).abs() < 0.02,
            "chance({p}) was true {share} of the time"
        );
    }
}

/// `pick` gives an item of the list, every one of them in time, and `None`
/// only when there is none.
#[test]
fn pick_gives_every_item_and_only_items() {
    let mut r = Rng::new(5);
    let none: [u8; 0] = [];
    assert_eq!(r.pick(&none), None);
    assert_eq!(r.pick(&[42]), Some(&42));
    let items = ["a", "b", "c", "d", "e"];
    let mut seen = [false; 5];
    for _ in 0..500 {
        let picked = r.pick(&items);
        let at = picked.and_then(|p| items.iter().position(|i| i == p));
        assert!(at.is_some(), "picked {picked:?}");
        if let Some(slot) = at.and_then(|i| seen.get_mut(i)) {
            *slot = true;
        }
    }
    assert_eq!(seen, [true; 5]);
}

/// `weighted` picks in proportion to the weights, never an index whose
/// weight is zero, negative or NaN, and `None` when no weight is over zero.
#[test]
fn weighted_follows_the_weights() {
    let mut r = Rng::new(77);
    for nothing in [
        &[][..],
        &[0.0][..],
        &[0.0, -1.0, -0.0][..],
        &[f32::NAN, -5.0][..],
    ] {
        for _ in 0..50 {
            assert_eq!(r.weighted(nothing), None, "{nothing:?}");
        }
    }
    let weights = [1.0f32, 0.0, 3.0, -2.0, f32::NAN, 4.0];
    let mut counts = [0u32; 6];
    for _ in 0..40_000 {
        let i = r.weighted(&weights);
        assert!(i.is_some());
        if let Some(c) = i.and_then(|i| counts.get_mut(i)) {
            *c += 1;
        }
    }
    let [one, zero, three, negative, nan, four] = counts;
    assert_eq!([zero, negative, nan], [0, 0, 0], "{counts:?}");
    for (count, share) in [(one, 1.0f32), (three, 3.0), (four, 4.0)] {
        let got = count as f32 / 40_000.0;
        assert!((got - share / 8.0).abs() < 0.02, "weight {share} got {got}");
    }
    // One weight alone is always chosen, however small or large.
    for lone in [f32::MIN_POSITIVE, 1.0e-30, 1.0, f32::MAX, f32::INFINITY] {
        for _ in 0..50 {
            assert_eq!(r.weighted(&[0.0, lone, 0.0]), Some(1), "weight {lone}");
        }
    }
    // Weights too large to add up still choose one of them.
    for _ in 0..200 {
        let i = r.weighted(&[f32::MAX, 0.0, f32::MAX]);
        assert!(i == Some(0) || i == Some(2), "{i:?}");
    }
}

/// Bits that differ between two numbers.
fn differing(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// `mix` stirs: one bit changed in either number changes about half the
/// bits of the result, whichever bit it is; and it has an order (the first
/// number is not the second).
#[test]
fn mix_changes_half_the_bits() {
    let mut total = 0u64;
    let mut cases = 0u64;
    for i in 0..64u64 {
        let (a, b) = (mix(i, 0xA), mix(i, 0xB));
        for bit in 0..64 {
            for flipped in [mix(a ^ (1 << bit), b), mix(a, b ^ (1 << bit))] {
                let d = differing(mix(a, b), flipped);
                assert!(
                    (6..=58).contains(&d),
                    "bit {bit} of case {i} changed {d} bits"
                );
                total += u64::from(d);
                cases += 1;
            }
        }
    }
    let mean = total as f64 / cases as f64;
    assert!(
        (mean - 32.0).abs() < 0.5,
        "a bit changes {mean} bits on average"
    );
    assert_ne!(mix(1, 2), mix(2, 1));
    // What a stream is named by (a part and a turn of a seed) never
    // collides for small numbers.
    let mut seen: Vec<u64> = (0..64u64)
        .flat_map(|a| (0..64u64).map(move |b| mix(mix(42, a), b)))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 64 * 64);
}

/// The first draw of each of a seed's streams, as a number in 0..1.
fn first(seed: u64, a: u64, b: u64) -> f64 {
    f64::from(Rng::stream(seed, a, b).unit())
}

/// Streams of one seed start far apart: the first draws of streams 0, 1, 2, ... of a seed, of a part's
/// turns, and of neighbouring seeds are spread evenly over 0..1 and one
/// does not follow from the one before it.
#[test]
fn streams_start_far_apart() {
    assert_ne!(Rng::stream(7, 1, 2), Rng::stream(7, 2, 1));
    assert_ne!(Rng::stream(7, 1, 2), Rng::stream(8, 1, 2));
    let n = 20_000u64;
    let rows: [Vec<f64>; 3] = [
        (0..n).map(|a| first(42, a, 0)).collect(),
        (0..n).map(|b| first(42, 3, b)).collect(),
        (0..n).map(|s| first(s, 0, 0)).collect(),
    ];
    for (which, draws) in rows.iter().enumerate() {
        let mean = draws.iter().sum::<f64>() / n as f64;
        assert!((mean - 0.5).abs() < 0.01, "row {which}: mean {mean}");
        // How far a draw goes with the one before it: 0 for unrelated
        // draws, within 3 / sqrt(n) by chance.
        let together: f64 = draws
            .iter()
            .zip(draws.iter().skip(1))
            .map(|(x, y)| (x - 0.5) * (y - 0.5))
            .sum::<f64>()
            / (n as f64 / 12.0);
        assert!(
            together.abs() < 0.03,
            "row {which}: neighbours go together by {together}"
        );
    }
}

/// A fork's draws are not its parent's: none of a fork's first draws is
/// among the parent's next ones, and two forks taken one after the other
/// differ in every draw.
#[test]
fn forks_are_their_own_streams() {
    for seed in seeds() {
        let mut parent = Rng::new(seed);
        let (mut fork, mut second) = (parent.fork(), parent.fork());
        let own: Vec<u64> = (0..8).map(|_| parent.next_u64()).collect();
        let child: Vec<u64> = (0..8).map(|_| fork.next_u64()).collect();
        let other: Vec<u64> = (0..8).map(|_| second.next_u64()).collect();
        assert!(
            child.iter().all(|v| !own.contains(v)),
            "seed {seed}: a fork drew its parent's draw"
        );
        assert!(
            other.iter().all(|v| !own.contains(v)),
            "seed {seed}: a fork drew its parent's draw"
        );
        assert!(
            child.iter().all(|v| !other.contains(v)),
            "seed {seed}: two forks drew the same"
        );
    }
}

/// `next_seed` stays under a million, takes any number, and walks every
/// seed under a million before it comes back to where it began.
#[test]
fn next_seed_walks_all_million() {
    for seed in seeds() {
        assert!(next_seed(seed) < 1_000_000);
        assert_eq!(next_seed(seed), next_seed(seed % 1_000_000));
    }
    let mut seen = vec![false; 1_000_000];
    let mut at = 0u64;
    for step in 0..1_000_000u32 {
        let slot = seen.get_mut(at as usize);
        assert!(
            slot.as_ref().is_some_and(|s| !**s),
            "seed {at} came twice, at step {step}"
        );
        if let Some(slot) = slot {
            *slot = true;
        }
        at = next_seed(at);
    }
    assert_eq!(at, 0, "after a million steps it is back at the start");
}

/// How far two rows of numbers go together: 0 for unrelated rows, 1 for the
/// same row (Pearson's coefficient, worked out here).
fn correlation(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len() as f64;
    let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
    let (mut both, mut vx, mut vy) = (0.0, 0.0, 0.0);
    for (x, y) in xs.iter().zip(ys) {
        both += (x - mx) * (y - my);
        vx += (x - mx) * (x - mx);
        vy += (y - my) * (y - my);
    }
    both / (vx * vy).sqrt()
}

/// Seeds near each other are unrelated from their first draw: over the
/// seeds 0 to 100,000 (the ones a player types), the first draw of a seed
/// says nothing about the first draw of the seed 1, 2, ... 16 after it.
/// Unrelated rows of 100,000 go together by 1/sqrt(100,000) = 0.003 by
/// chance; four times that is allowed.
#[test]
fn nearby_seeds_are_unrelated() {
    let n = 100_000usize;
    let first: Vec<f64> = (0..n as u64 + 16)
        .map(|seed| f64::from(Rng::new(seed).unit()))
        .collect();
    for lag in 1..=16 {
        let together = correlation(&first[..n], &first[lag..n + lag]);
        assert!(
            together.abs() < 4.0 / (n as f64).sqrt(),
            "a seed and the seed {lag} after it go together by {together}"
        );
    }
}

/// A hash as a number: its top 24 bits over 2^24, so 0 for a hash of all
/// zeros, the last number before 1 for all ones, and exactly a half from
/// the top bit alone. `Rng::unit` is that of the generator's next draw.
#[test]
fn a_hash_is_a_number_from_its_top_bits() {
    assert_eq!(unit(0), 0.0);
    assert_eq!(unit(u64::MAX), 1.0 - 1.0 / 16_777_216.0);
    assert_eq!(unit(1 << 63), 0.5);
    assert_eq!(unit((1 << 40) - 1), 0.0, "the low 40 bits do not count");
    assert_eq!(unit(1 << 40), 1.0 / 16_777_216.0);
    for seed in seeds() {
        let (mut a, mut b) = (Rng::new(seed), Rng::new(seed));
        assert_eq!(a.unit(), unit(b.next_u64()));
    }
}

/// A cell's draws say nothing about where the cell is, about each other, or
/// about the cells beside it. (The fault this replaces: a desert whose
/// plants' height, kind and turn were each a function of the plant's x.)
/// Over a patch of 300 by 300 cells, four draws per cell: unrelated rows of
/// 90,000 go together by 0.0033 by chance; four times that is allowed.
#[test]
fn a_cells_draws_are_unrelated_to_its_place_and_to_each_other() {
    let limit = 4.0 / 300.0;
    let cells: Vec<(i32, i32)> = (-150..150)
        .flat_map(|i| (-150..150).map(move |j| (i, j)))
        .collect();
    for seed in [0u64, 1, 77, 123_456] {
        let draw = |salt: u64, di: i32, dj: i32| -> Vec<f64> {
            cells
                .iter()
                .map(|(i, j)| f64::from(unit(cell(seed, salt, i + di, j + dj))))
                .collect()
        };
        let east: Vec<f64> = cells.iter().map(|(i, _)| f64::from(*i)).collect();
        let south: Vec<f64> = cells.iter().map(|(_, j)| f64::from(*j)).collect();
        let draws: Vec<Vec<f64>> = (0..4).map(|salt| draw(salt, 0, 0)).collect();
        for (salt, row) in draws.iter().enumerate() {
            let mean = row.iter().sum::<f64>() / row.len() as f64;
            assert!(
                (mean - 0.5).abs() < 0.01,
                "seed {seed}, salt {salt}: {mean}"
            );
            for (what, place) in [("x", &east), ("z", &south)] {
                let together = correlation(row, place);
                assert!(
                    together.abs() < limit,
                    "seed {seed}: draw {salt} goes with the cell's {what} by {together}"
                );
            }
            for (other, with) in draws.iter().enumerate().skip(salt + 1) {
                let together = correlation(row, with);
                assert!(
                    together.abs() < limit,
                    "seed {seed}: draws {salt} and {other} go together by {together}"
                );
            }
            // The cell to the east, to the south, and the mirrored cell.
            for (di, dj) in [(1, 0), (0, 1), (1, 1)] {
                let together = correlation(row, &draw(salt as u64, di, dj));
                assert!(
                    together.abs() < limit,
                    "seed {seed}: draw {salt} goes with its neighbour's by {together}"
                );
            }
        }
        let mirrored: Vec<f64> = cells
            .iter()
            .map(|(i, j)| f64::from(unit(cell(seed, 0, *j, *i))))
            .collect();
        let together = correlation(&draws[0], &mirrored);
        assert!(
            together.abs() < limit,
            "seed {seed}: (i, j) and (j, i): {together}"
        );
    }
}

/// Two draws of a cell fill the square evenly: split into 8 by 8, every
/// part gets its sixty-fourth of the cells to within a fifth. (Two draws
/// can be unrelated on average and still leave parts of the square empty.)
#[test]
fn two_draws_of_a_cell_fill_the_square() {
    let mut parts = [0u32; 64];
    for i in -200..200 {
        for j in -200..200 {
            let (a, b) = (unit(cell(9, 0, i, j)), unit(cell(9, 1, i, j)));
            parts[(a * 8.0) as usize * 8 + (b * 8.0) as usize] += 1;
        }
    }
    for (at, count) in parts.iter().enumerate() {
        assert!(
            count.abs_diff(2_500) < 500,
            "part {at} holds {count} of 2500"
        );
    }
}

/// A cell is named by its seed, salt and whole-numbered place, whatever
/// width the numbers come in; no two cells of a patch, salts of a cell or
/// seeds of a cell share a hash; and a grid in space with one level is not
/// the flat grid.
#[test]
fn a_cell_is_its_seed_salt_and_place() {
    assert_eq!(cell(5, 6, 7i32, -8i32), cell(5, 6, 7i64, -8i64));
    assert_eq!(cell(5, 6, 7u8, -8i8), cell(5, 6, 7i64, -8i64));
    assert_eq!(
        cell3(5, 6, 7i32, -8i16, 9u8),
        cell3(5, 6, 7i64, -8i64, 9i64)
    );
    let mut seen: Vec<u64> = Vec::new();
    for i in -40i64..40 {
        for j in -40i64..40 {
            seen.push(cell(3, 0, i, j));
            seen.push(cell(3, 1, i, j));
            seen.push(cell(4, 0, i, j));
            seen.push(cell3(3, 0, i, j, 0));
            seen.push(cell3(3, 0, i, 0, j));
        }
    }
    // (The line j = 0 of the two grids in space is the same cells.)
    let count = seen.len() - 80;
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), count);
    // The ends of the number range are cells like any other.
    assert_ne!(
        cell(1, 0, i64::MAX, i64::MIN),
        cell(1, 0, i64::MIN, i64::MAX)
    );
    assert_ne!(cell(1, 0, i64::MAX, 0), cell(1, 0, i64::MIN, 0));
}

/// A text's seed: the same text gives the same seed, every byte and its
/// place count, and one letter changed changes about half the bits.
#[test]
fn a_text_is_a_seed() {
    assert_eq!(from_text("north ridge"), from_text("north ridge"));
    let texts = [
        "",
        " ",
        "a",
        "b",
        "ab",
        "ba",
        "aa",
        "a ",
        "A",
        "north ridge",
        "north ridgf",
        "ß",
    ];
    for (at, one) in texts.iter().enumerate() {
        for other in texts.iter().skip(at + 1) {
            assert_ne!(from_text(one), from_text(other), "{one:?} and {other:?}");
        }
    }
    let mut changed = 0u32;
    for letter in b'a'..=b'z' {
        let (text, next) = (
            format!("world {}", letter as char),
            format!("world {}", (letter + 1) as char),
        );
        let bits = differing(from_text(&text), from_text(&next));
        assert!((12..=52).contains(&bits), "{text:?}: {bits} bits changed");
        changed += bits;
    }
    let mean = f64::from(changed) / 26.0;
    assert!(
        (mean - 32.0).abs() < 4.0,
        "a letter changes {mean} bits on average"
    );
}

/// A shuffle keeps every item, once, and makes every order: of the 24
/// orders of four items each comes up about as often as the others. None
/// and one item stay as they are.
#[test]
fn a_shuffle_keeps_the_items_and_makes_every_order() {
    let mut r = Rng::new(52);
    let mut none: [u8; 0] = [];
    r.shuffle(&mut none);
    let mut one = [7];
    r.shuffle(&mut one);
    assert_eq!(one, [7]);
    let mut many: Vec<u32> = (0..500).collect();
    r.shuffle(&mut many);
    assert_ne!(many, (0..500).collect::<Vec<u32>>());
    many.sort_unstable();
    assert_eq!(many, (0..500).collect::<Vec<u32>>());
    let mut orders = std::collections::BTreeMap::new();
    for _ in 0..24_000 {
        let mut four = [0u8, 1, 2, 3];
        r.shuffle(&mut four);
        *orders.entry(four).or_insert(0u32) += 1;
    }
    assert_eq!(orders.len(), 24);
    for (order, count) in orders {
        assert!(
            count.abs_diff(1_000) < 150,
            "{order:?} came up {count} times of 1000"
        );
    }
}
