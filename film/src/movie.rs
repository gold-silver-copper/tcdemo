//! A film as text: a title, a tempo, and its shots in order, one a line.
//!
//! ```text
//! # a comment
//! title TERMINAL COLLECTIVE
//! bpm 140
//! # shot      | bars | cut  | year | title
//! teletype    | 8    | fade |      |
//! tek         | 8    | cut  | 1974 | TEKTRONIX 4014
//! ```
//!
//! `bars` are the score's (4/4 at the film's `bpm`); `cut` is `fade` (up
//! from black) or `cut` (straight on from the shot before: the shot makes
//! its own transition). Fields are trimmed; the last two may be empty.

pub struct Shot {
    /// The shot's name ([`crate::terminal::NAMES`]).
    pub name: String,
    pub bars: u32,
    /// Straight on from the shot before, no fade.
    pub cut: bool,
    pub year: String,
    pub title: String,
}

pub struct Movie {
    pub title: String,
    /// The score's tempo (`bpm 140`): a bar lasts 240 / bpm seconds.
    pub bpm: f32,
    pub shots: Vec<Shot>,
}

pub fn parse(text: &str) -> Result<Movie, String> {
    let mut movie = Movie { title: "film".into(), bpm: crate::terminal::BPM, shots: vec![] };
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let at = |e: String| format!("line {}: {e}", n + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(t) = line.strip_prefix("title ") {
            movie.title = t.trim().into();
            continue;
        }
        if let Some(t) = line.strip_prefix("bpm ") {
            movie.bpm = t.trim().parse().map_err(|_| at(format!("bpm {t:?}")))?;
            continue;
        }
        let f: Vec<&str> = line.split('|').map(str::trim).collect();
        let get = |i: usize| f.get(i).copied().unwrap_or("");
        if f.len() < 3 {
            return Err(at(format!("a shot needs at least 3 fields, not {}", f.len())));
        }
        movie.shots.push(Shot {
            name: get(0).into(),
            bars: get(1).parse().map_err(|_| at(format!("bars {:?}", get(1))))?,
            cut: match get(2) {
                "cut" => true,
                "fade" => false,
                c => return Err(at(format!("cut {c:?}: fade or cut"))),
            },
            year: get(3).into(),
            title: get(4).into(),
        });
    }
    Ok(movie)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_film_parses_and_names_real_shots() {
        let movie = super::parse(crate::FILM).unwrap_or_else(|e| panic!("{e}"));
        assert!(!movie.shots.is_empty());
        assert_eq!(movie.bpm, crate::terminal::BPM);
        for s in &movie.shots {
            assert!(crate::terminal::find(&s.name).is_some(), "no shot {}", s.name);
        }
    }
}
