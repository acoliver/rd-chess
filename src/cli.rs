use std::{error::Error, path::PathBuf};

fn explanation_args(
    args: &mut impl Iterator<Item = std::ffi::OsString>,
) -> Result<(String, String)> {
    let fen = args.next().ok_or("--explain requires FEN and UCI")?;
    let uci = args.next().ok_or("--explain requires FEN and UCI")?;
    Ok((
        fen.into_string().map_err(|_| "FEN must be UTF-8")?,
        uci.into_string().map_err(|_| "UCI must be UTF-8")?,
    ))
}

const VALUE_FLAGS: &[&str] = &[
    "--load",
    "--data-dir",
    "--save",
    "--capture",
    "--view",
    "--width",
    "--height",
    "--seed",
    "--moves",
    "--review-moves",
    "--review-fen",
    "--play",
    "--level",
    "--lesson",
    "--puzzle",
    "--pgn-check",
    "--review-pgn",
    "--review-game",
    "--review-side",
];

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub enum UiInspection {
    Title,
}

pub struct Options {
    pub load: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub save: Option<PathBuf>,
    pub capture: Option<PathBuf>,
    pub ui_inspection: Option<UiInspection>,
    pub window: bool,
    pub view: String,
    pub view_explicit: bool,
    pub width: u32,
    pub height: u32,
    pub seed: Option<u64>,
    pub moves: Option<String>,
    pub review_moves: Option<String>,
    pub review_fen: Option<String>,
    pub play: Option<chess3d::Side>,
    pub level: Option<u8>,
    pub explain: Option<(String, String)>,
    pub explain_verbose: bool,
    pub lesson: Option<String>,
    pub puzzle: Option<String>,
    pub pgn_check: Option<PathBuf>,
    pub review_pgn: Option<PathBuf>,
    pub review_game: Option<usize>,
    pub review_side: Option<chess3d::Side>,
}

impl Options {
    fn initial() -> Self {
        Self {
            load: None,
            data_dir: None,
            save: None,
            capture: None,
            ui_inspection: None,
            window: false,
            view: "hero".into(),
            view_explicit: false,
            width: 1280,
            height: 960,
            seed: None,
            moves: None,
            review_moves: None,
            review_fen: None,
            play: None,
            level: None,
            explain: None,
            explain_verbose: false,
            lesson: None,
            puzzle: None,
            pgn_check: None,
            review_pgn: None,
            review_game: None,
            review_side: None,
        }
    }

    pub fn parse() -> Result<Option<Self>> {
        let mut options = Self::initial();
        let mut flags = Vec::new();
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            let flag = arg.to_string_lossy();
            flags.push(flag.to_string());
            if flag == "--help" {
                print_help();
                return Ok(None);
            }
            if flag == "--explain" {
                if options.explain.is_some() {
                    return Err("--explain cannot be combined with another --explain".into());
                }
                options.explain = Some(explanation_args(&mut args)?);
                continue;
            }
            if flag == "--explain-verbose" {
                if options.explain_verbose {
                    return Err("--explain-verbose may only be specified once".into());
                }
                options.explain_verbose = true;
                continue;
            }
            if flag == "--inspect-title" {
                options.ui_inspection = Some(UiInspection::Title);
                continue;
            }
            if flag == "--window" {
                options.window = true;
                continue;
            }
            if !VALUE_FLAGS.contains(&flag.as_ref()) {
                return Err(format!("unknown argument {flag}; use --help").into());
            }
            let value = args
                .next()
                .ok_or_else(|| format!("{flag} requires a value"))?;
            options.set_value(&flag, value)?;
        }
        options.validate_modes(&flags)?;
        options.validate()?;
        Ok(Some(options))
    }

    fn set_value(&mut self, flag: &str, value: std::ffi::OsString) -> Result<()> {
        let text = value.to_string_lossy().into_owned();
        match flag {
            "--load" => self.load = Some(PathBuf::from(value)),
            "--pgn-check" => self.pgn_check = Some(PathBuf::from(value)),
            "--review-pgn" => self.review_pgn = Some(PathBuf::from(value)),
            "--review-game" => self.review_game = Some(text.parse()?),
            "--review-side" => self.review_side = Some(parse_side(&text)?),
            "--data-dir" => self.data_dir = Some(PathBuf::from(value)),
            "--save" => self.save = Some(PathBuf::from(value)),
            "--capture" => self.capture = Some(PathBuf::from(value)),
            "--view" => {
                self.view = text;
                self.view_explicit = true;
            }
            "--width" => self.width = text.parse()?,
            "--height" => self.height = text.parse()?,
            "--seed" => self.seed = Some(text.parse()?),
            "--moves" => self.moves = Some(text),
            "--review-moves" => self.review_moves = Some(text),
            "--review-fen" => self.review_fen = Some(text),
            "--lesson" => self.lesson = Some(text),
            "--puzzle" => self.puzzle = Some(text),
            "--play" => {
                self.play = Some(match text.as_str() {
                    "white" => chess3d::Side::Ivory,
                    "black" => chess3d::Side::Onyx,
                    _ => return Err("--play must be white or black".into()),
                });
            }
            "--level" => {
                let level = text.parse()?;
                if !(1..=8).contains(&level) {
                    return Err("--level must be 1..=8".into());
                }
                self.level = Some(level);
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn validate_computer(&self) -> Result<()> {
        match (self.play, self.level) {
            (None, Some(_)) => return Err("--level requires --play".into()),
            (Some(_), None) => return Err("--play requires --level".into()),
            _ => (),
        }
        if self.play.is_some() {
            if !self.window {
                return Err("--play requires --window".into());
            }
            if self.load.is_some() || self.view == "lineup" || self.moves.is_some() {
                return Err(
                    "--play starts a new game; cannot use --load, --moves or lineup".into(),
                );
            }
        }
        Ok(())
    }

    fn validate_modes(&self, flags: &[String]) -> Result<()> {
        if self.ui_inspection.is_some()
            && flags
                .iter()
                .any(|flag| !["--inspect-title", "--width", "--height"].contains(&flag.as_str()))
        {
            return Err(
                "--inspect-title cannot be combined with options except --width and --height"
                    .into(),
            );
        }
        if self.pgn_check.is_some() && flags.iter().any(|flag| flag != "--pgn-check") {
            return Err("--pgn-check cannot be combined with other modes/options".into());
        }
        if self.validate_review_pgn(flags)? {
            return Ok(());
        }
        if self.explain_verbose && self.explain.is_none() {
            return Err("--explain-verbose requires --explain".into());
        }
        if self.review_fen.is_some() && self.review_moves.is_none() {
            return Err("--review-fen requires --review-moves".into());
        }
        let (allowed, message): (&[&str], &str) = if self.explain.is_some() {
            (
                &["--explain", "--explain-verbose"],
                "--explain cannot be combined with other arguments except --explain-verbose",
            )
        } else if self.review_moves.is_some() {
            (
                &["--review-moves", "--review-fen"],
                "--review-moves cannot be combined with other inspection, play, editor or rendering options",
            )
        } else if self.lesson.is_some() {
            (
                &["--lesson"],
                "teaching inspection cannot combine modes or game/editor options; --lesson cannot be combined",
            )
        } else if self.puzzle.is_some() {
            (
                &["--puzzle"],
                "teaching inspection cannot combine modes or game/editor options; --puzzle cannot be combined",
            )
        } else {
            return Ok(());
        };
        if flags.iter().any(|flag| !allowed.contains(&flag.as_str())) {
            return Err(message.into());
        }
        Ok(())
    }

    fn validate_review_pgn(&self, flags: &[String]) -> Result<bool> {
        if self.review_pgn.is_none() && self.review_game.is_some() {
            return Err("--review-game requires --review-pgn".into());
        }
        if self.review_pgn.is_none() && self.review_side.is_some() {
            return Err("--review-side requires --review-pgn".into());
        }
        if self.review_game == Some(0) {
            return Err("--review-game must be at least 1".into());
        }
        if self.review_pgn.is_some()
            && flags.iter().any(|flag| {
                !["--review-pgn", "--review-game", "--review-side"].contains(&flag.as_str())
            })
        {
            return Err("--review-pgn cannot be combined with other inspection, play, editor or rendering options".into());
        }
        Ok(self.review_pgn.is_some())
    }

    fn validate(&self) -> Result<()> {
        if self.ui_inspection.is_some() && !cfg!(feature = "viewer") {
            return Err("--inspect-title requires the optional viewer feature".into());
        }
        self.validate_computer()?;
        if self.window && self.capture.is_some() {
            return Err("--capture and --window cannot be combined; run them separately".into());
        }
        if self.window && !cfg!(feature = "viewer") {
            return Err("--window requires the optional viewer feature; run: cargo run -p chess3d --features viewer -- --window".into());
        }
        if !(64..=4096).contains(&self.width) || !(64..=4096).contains(&self.height) {
            return Err("dimensions must be 64..=4096 pixels".into());
        }
        if !["hero", "overhead", "lineup"].contains(&self.view.as_str()) {
            return Err("--view must be hero, overhead, or lineup".into());
        }
        if self.load.is_some() && self.seed.is_some() {
            return Err(
                "--seed cannot be combined with --load; loaded seed/style are authoritative".into(),
            );
        }
        if self.moves.is_some() && (self.load.is_some() || self.view == "lineup") {
            return Err(
                "--moves starts a legal initial game and cannot use --load or lineup".into(),
            );
        }
        if self.moves.is_some() && self.capture.is_some() && !cfg!(feature = "viewer") {
            return Err("--moves --capture requires --features viewer for retained capture".into());
        }
        if let Some(path) = &self.capture {
            let capture = super::resolved_path(path)?;
            for path in self.load.iter().chain(self.save.iter()) {
                if super::resolved_path(path)? == capture {
                    return Err("capture path must differ from load/save position paths".into());
                }
            }
        }
        Ok(())
    }
}

fn parse_side(text: &str) -> Result<chess3d::Side> {
    match text {
        "white" => Ok(chess3d::Side::Ivory),
        "black" => Ok(chess3d::Side::Onyx),
        _ => Err("--review-side must be white or black".into()),
    }
}

fn print_help() {
    println!(
        "chess3d [--load position.json] [--save position.json] [--moves \"e2e4 e7e5\"]\n\
        [--capture image.png | --window] [--view hero|overhead|lineup]\n\
        [--width px --height px] [--seed n] [--play white|black --level 1..8]\n\
        [--lesson ID | --puzzle ID] (CPU-only teaching inspection; exclusive with review/explain)\n\
        --inspect-title [--width px --height px] prints resolved UI rectangles without a GPU (viewer).\n\
        Window and retained move capture require: cargo run -p chess3d --features viewer --\n\
        Play: left click select/move, U/Backspace undo, R restart, Escape cancel/menu (editor: exit).\n\
        View: left-drag orbit, wheel zoom, Home reset; editor R/Home reset.\n\
        --data-dir PATH overrides the application save/settings directory.\n\
        --play chooses the human side against a computer; --seed also seeds its replies.\n\
        --explain <fen> <uci> prints a CPU-only verified explanation.\n\
        --explain-verbose adds developer diagnostics; no other options may accompany --explain.\n\
        --pgn-check file.pgn validates games and prints final FEN/result without a GPU.\n\
        --review-pgn file.pgn [--review-game N] [--review-side white|black] reviews a game. --moves applies legal UCI moves from the initial game; --load is editor-only.\n\
        --review-moves \"e2e4 e7e5\" [--review-fen \"FEN\"] prints CPU-only neutral review.\n\
        Review moments use the initial side to move unless --review-side is specified.\n\
        CPU inspection modes are exclusive; no game/editor/rendering or --data-dir options.\n\
        Only --inspect-title accepts --width/--height to resolve layout; it rejects --view.\n\
        --save writes the current position before capture/window; camera orbit is not saved."
    );
}
