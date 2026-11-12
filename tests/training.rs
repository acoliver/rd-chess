#![cfg(feature = "viewer")]
use chess3d::{
    CameraPreset,
    retained::{BoardDriver, RetainedBoard, viewer_options},
    rules::ChessState,
    teaching::{PuzzlePack, rating_band},
};
use std::collections::BTreeSet;
use worldrunner::scene::{
    gpu::{SceneView, Viewport},
    viewer::{KeyCode, LogicalKey, MouseButton, RetainedInput},
};

fn fixture() -> BoardDriver {
    let board = RetainedBoard::new(ChessState::initial(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver.show_title().unwrap();
    driver
}
fn key(driver: &mut BoardDriver, name: &str) {
    for pressed in [true, false] {
        driver
            .handle_input(
                &RetainedInput::Key {
                    key: name.into(),
                    logical: LogicalKey::Character(name.into()),
                    physical: KeyCode::Enter.into(),
                    pressed,
                    repeat: false,
                },
                None,
                None,
            )
            .unwrap();
    }
}

#[test]
fn title_opens_lessons_with_keyboard() {
    let mut driver = fixture();
    for name in ["arrowdown", "arrowdown", "enter"] {
        key(&mut driver, name);
    }
    assert_eq!(format!("{:?}", driver.screen()), "Lessons");
    assert!(!driver.exit_requested());
}

const PIN: usize = 2;

fn click(driver: &mut BoardDriver, point: [f64; 2]) {
    let options = viewer_options(
        driver.board().unwrap().scene(),
        CameraPreset::Overhead,
        [800, 600],
    );
    let view = SceneView::new(
        driver.camera_pose().unwrap(),
        options.camera,
        Viewport {
            width: 800,
            height: 600,
        },
    )
    .unwrap();
    for input in [
        RetainedInput::PointerMoved(point),
        RetainedInput::Button {
            button: MouseButton::Left,
            pressed: true,
        },
        RetainedInput::Button {
            button: MouseButton::Left,
            pressed: false,
        },
    ] {
        driver.handle_input(&input, Some(&view), None).unwrap();
    }
}
fn next(driver: &mut BoardDriver) {
    click(driver, [240., 565.]);
}
/// Opens the Puzzles browser from the title with the first band focused.
fn puzzles_screen(driver: &mut BoardDriver) {
    driver.show_title().unwrap();
    for name in ["home", "arrowdown", "arrowdown", "arrowdown", "enter"] {
        key(driver, name);
    }
    assert_eq!(format!("{:?}", driver.screen()), "Puzzles");
}
fn choose_tactic(driver: &mut BoardDriver, index: usize) {
    puzzles_screen(driver);
    // Tab visits every row: the four band rows first, then the tactic rows in order.
    for _ in 0..4 + index {
        key(driver, "tab");
    }
    key(driver, "enter");
}
fn choose_band(driver: &mut BoardDriver, index: usize) {
    puzzles_screen(driver);
    key(driver, "home");
    for _ in 0..index {
        key(driver, "arrowdown");
    }
    key(driver, "enter");
}
/// The id and rating of the puzzle on screen, read from its panel heading.
fn current_puzzle(driver: &BoardDriver) -> String {
    let heading = driver.panel_text().lines().next().unwrap().to_owned();
    let id = heading.strip_prefix("Puzzle ").expect(&heading);
    id.split(' ').next().unwrap().to_owned()
}
fn solve_order(driver: &mut BoardDriver, presses: usize) -> Vec<String> {
    assert_eq!(format!("{:?}", driver.screen()), "Puzzle");
    let mut seen = vec![current_puzzle(driver)];
    for _ in 0..presses {
        next(driver);
        assert_eq!(format!("{:?}", driver.screen()), "Puzzle");
        seen.push(current_puzzle(driver));
    }
    seen
}
fn bundled_ids(tag: &str, band: Option<&str>) -> BTreeSet<String> {
    PuzzlePack::bundled()
        .unwrap()
        .puzzles()
        .iter()
        .filter(|p| p.has_theme(tag) && band.is_none_or(|b| rating_band(p.rating) == b))
        .map(|p| p.id.clone())
        .collect()
}

#[test]
fn pin_then_next_only_yields_pin_puzzles_across_bands() {
    let mut driver = fixture();
    choose_tactic(&mut driver, PIN);
    let pack = PuzzlePack::bundled().unwrap();
    let seen = solve_order(&mut driver, 40);
    assert_eq!(seen.len(), 41);
    let mut bands = BTreeSet::new();
    for id in &seen {
        let puzzle = pack.puzzle(id).unwrap();
        assert!(puzzle.has_theme("pin"), "{id} has themes {}", puzzle.themes);
        bands.insert(rating_band(puzzle.rating));
    }
    assert_eq!(bands.len(), 3, "pin puzzles span every rating band");
    assert!(seen.iter().collect::<BTreeSet<_>>().len() > 30);
}

#[test]
fn tactic_and_band_choices_yield_their_intersection() {
    let mut driver = fixture();
    choose_tactic(&mut driver, PIN);
    choose_band(&mut driver, 1);
    let expected = bundled_ids("pin", Some("under-1200"));
    assert_eq!(expected.len(), 17);
    let seen = solve_order(&mut driver, expected.len() + 3);
    assert_eq!(seen.iter().cloned().collect::<BTreeSet<_>>(), expected);
    // Choosing the tactic again keeps the band, and choosing a band keeps the tactic.
    choose_tactic(&mut driver, PIN + 1);
    let expected = bundled_ids("skewer", Some("under-1200"));
    let seen = solve_order(&mut driver, expected.len() + 3);
    assert_eq!(seen.iter().cloned().collect::<BTreeSet<_>>(), expected);
}

#[test]
fn all_tactic_keeps_every_puzzle_in_the_band() {
    let mut driver = fixture();
    choose_band(&mut driver, 3);
    let pack = PuzzlePack::bundled().unwrap();
    for id in solve_order(&mut driver, 20) {
        assert_eq!(rating_band(pack.puzzle(&id).unwrap().rating), "1800-plus");
    }
}

#[test]
fn a_combination_without_puzzles_states_that_instead_of_failing() {
    let mut driver = fixture();
    let only = PuzzlePack::from_json(
        &serde_json::json!({"version": 1,
            "source": "https://database.lichess.org/lichess_db_puzzle.csv.zst",
            "puzzles": [{"PuzzleId": "00sHx",
                "FEN": "q3k1nr/1pp1nQpp/3p4/1P2p3/4P3/B1PP1b2/B5PP/5K2 b k - 0 17",
                "Moves": "e8d7 a2e6 d7d8 f7f8", "Rating": 1760,
                "Themes": "mate mateIn2 middlegame short"}]})
        .to_string(),
    )
    .unwrap();
    driver.set_puzzle_pack(only).unwrap();
    // The pack offers All and Mate in 2 only. Its one puzzle is in the 1200-1799 band.
    choose_tactic(&mut driver, 1);
    assert_eq!(current_puzzle(&driver), "00sHx");
    choose_band(&mut driver, 1);
    assert_eq!(format!("{:?}", driver.screen()), "Puzzles");
    assert!(
        driver
            .panel_text()
            .starts_with("No puzzles match Mate in 2, band under-1200."),
        "{}",
        driver.panel_text()
    );
    choose_band(&mut driver, 2);
    assert_eq!(current_puzzle(&driver), "00sHx");
}
