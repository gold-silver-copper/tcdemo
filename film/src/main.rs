//! TERMINAL COLLECTIVE: a demo of classic terminals in a computer science
//! lab at night, each lit by its own screen. The film is a text file naming
//! its shots, with bars of a hand-written score and a caption each
//! ([`movie`]); the stage loads the shots on a thread of their own, fades
//! and captions them and plays the score under them ([`stage`]).
//!
//! ```text
//! tcdemo                            play the film (movies/terminal.film, built in)
//! tcdemo MOVIE.film                 play a film file
//! tcdemo --from 5                   from its sixth shot
//! tcdemo --shots                    every shot by name
//! tcdemo --shot vt100               one shot, 15 s
//! tcdemo --wav PATH                 the score as a WAV file, offline
//! tcdemo ... --script 1280x720      offscreen, commands on stdin (window::script)
//! ```

mod chip;
mod movie;
mod stage;
mod terminal;
mod voices;

/// The film played when no file is named.
const FILM: &str = include_str!("../../movies/terminal.film");

fn main() -> Result<(), String> {
    let launch = window::Launch::from_env(window::Seeded::No)?;
    let args = &launch.args;
    if args.iter().any(|a| a == "--shots") {
        for name in terminal::NAMES {
            println!("{name}");
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--shot") {
        let name = args.get(i + 1).ok_or("--shot NAME")?;
        let scene = terminal::find(name).ok_or_else(|| format!("no shot {name} (tcdemo --shots lists them)"))?;
        let entry = stage::Entry { scene, seconds: 15.0, year: String::new(), title: name.clone(), cut: false };
        return stage::run(&launch, name, vec![entry], None);
    }
    let (path, text) = match args.iter().find(|a| a.ends_with(".film")) {
        Some(path) => (path.as_str(), std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?),
        None => ("movies/terminal.film", FILM.to_string()),
    };
    let movie = movie::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let bpm = movie.bpm;
    let parts: Vec<(u32, String)> = movie.shots.iter().map(|s| (s.bars, s.name.clone())).collect();
    if let Some(i) = args.iter().position(|a| a == "--wav") {
        let out = args.get(i + 1).ok_or("--wav PATH")?;
        let mut song = chip::Chip::new(bpm, &parts)?;
        let mut samples = vec![0.0f32; (song.seconds() * dsp::SR) as usize * 2];
        for piece in samples.chunks_mut(2048) {
            play::Render::render(&mut song, piece);
        }
        play::wav::write(std::path::Path::new(out), &samples).map_err(|e| format!("{out}: {e}"))?;
        println!("{out}: {:.1} s", song.seconds());
        return Ok(());
    }
    let bar = 240.0 / bpm;
    let mut entries = Vec::new();
    for s in movie.shots {
        let scene = terminal::find(&s.name).ok_or_else(|| format!("{path}: no shot {}", s.name))?;
        entries.push(stage::Entry { scene, seconds: s.bars as f32 * bar, year: s.year, title: s.title, cut: s.cut });
    }
    let music: stage::Music = Box::new(move |out: &play::Out| match chip::Chip::new(bpm, &parts) {
        Ok(song) => Box::new(out.music(song)) as Box<dyn std::any::Any>,
        Err(e) => {
            eprintln!("tcdemo: no score: {e}");
            Box::new(())
        }
    });
    stage::run(&launch, &movie.title, entries, Some(music))
}
