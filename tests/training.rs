#![cfg(feature = "viewer")]
use chess3d::{
    CameraPreset, Square,
    retained::{BoardDriver, RetainedBoard, Screen, viewer_options},
    rules::ChessState,
    teaching::{AnnotationPalette, PuzzlePack, rating_band},
};
use glam::Vec3;
use std::collections::BTreeSet;
use worldrunner::{
    scene::{
        gpu::{SceneView, Viewport},
        viewer::{KeyCode, LogicalKey, MouseButton, RetainedInput},
    },
    ui::plan::ui::annotations::{AnnotationPoint, AnnotationPrimitive},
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

fn click_in_view(driver: &mut BoardDriver, point: [f64; 2]) {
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
    click_in_view(driver, [240., 565.]);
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
fn advanced_pawn_tactic_after_last_band_keeps_the_band_selected() {
    let mut driver = fixture();
    choose_band(&mut driver, 3);
    choose_tactic(&mut driver, 10);
    let expected = bundled_ids("advancedPawn", Some("1800-plus"));
    assert!(!expected.is_empty());
    let seen = solve_order(&mut driver, expected.len());
    assert_eq!(seen.into_iter().collect::<BTreeSet<_>>(), expected);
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
#[test]
fn why_uses_black_move_title_and_clears_on_undo_restart_and_load() {
    let root = tempfile::tempdir().unwrap();
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    driver.open_store(root.path().to_path_buf());
    driver.save_game(1).unwrap();
    driver.play_uci("e2e4").unwrap();
    driver.play_uci("e7e5").unwrap();
    why(&mut driver);
    assert!(driver.panel_text().starts_with("Black's move e5\n"));
    driver.undo().unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert!(driver.panel_text().starts_with("White's move e4\n"));
    driver.play_uci("e7e5").unwrap();
    why(&mut driver);
    driver.restart().unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_cleared(&driver);
    key(&mut driver, "escape");
    driver.play_uci("e2e4").unwrap();
    why(&mut driver);
    driver.load_game(1).unwrap();
    why(&mut driver);
    assert_cleared(&driver);
}

fn playable(fen: &str) -> BoardDriver {
    let board = RetainedBoard::new(ChessState::from_fen(fen).unwrap(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver
}

fn why(driver: &mut BoardDriver) {
    key(driver, "escape");
    click(driver, [400., 536.]);
}

fn click(driver: &mut BoardDriver, point: [f64; 2]) {
    use worldrunner::scene::{
        gpu::{SceneView, Viewport},
        viewer::MouseButton,
    };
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

#[test]
fn why_explains_a_two_player_hanging_queen_and_publishes_both_arrows() {
    let mut driver = playable("3r3k/8/8/8/8/8/8/3Q2K1 w - - 0 1");
    driver.play_uci("d1d4").unwrap();
    assert_cleared(&driver);
    let play_marks = driver.board_annotations();
    assert_eq!(play_marks.len(), 6);
    why(&mut driver);
    assert!(driver.panel_text().starts_with("White's move Qd4+\n"));
    assert!(driver.panel_text().contains("queen on d4 hanging"));
    assert_explanation_arrows(&driver);
    why(&mut driver);
    assert_cleared(&driver);
    assert_eq!(driver.board_annotations(), play_marks);
}

fn assert_explanation_arrows(driver: &BoardDriver) {
    let annotations = driver.board_annotations();
    assert_eq!(annotations.len(), 4);
    for (index, text) in [(1, "Better"), (3, "Threat")] {
        assert!(matches!(
            annotations[index - 1].primitive,
            AnnotationPrimitive::Arrow { .. }
        ));
        assert!(
            matches!(&annotations[index].primitive, AnnotationPrimitive::Label { run, .. } if run.text == text)
        );
    }
}

#[test]
fn text_only_why_replaces_play_marks_until_the_explanation_clears() {
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    driver.play_uci("e2e4").unwrap();
    assert_cleared(&driver);
    let marks = driver.board_annotations();
    assert_eq!(marks.len(), 2);
    why(&mut driver);
    assert!(driver.panel_text().starts_with("White's move e4\n"));
    assert!(driver.board_annotations().is_empty());
    why(&mut driver);
    assert_cleared(&driver);
    assert_eq!(driver.board_annotations(), marks);
}

#[test]
fn why_keeps_computer_reply_text_and_names_the_humans_move() {
    use chess3d::{
        Side,
        retained::ComputerGame,
        teaching::{Budget, explain_reply},
    };
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    driver
        .set_computer(ComputerGame::new(Side::Onyx, 1, 42).unwrap())
        .unwrap();
    let before = driver.board().unwrap().game().clone();
    let mv = before.parse_uci("g1f3").unwrap();
    let expected = explain_reply(&before, mv, Budget::default()).unwrap();
    driver.play_uci("g1f3").unwrap();
    why(&mut driver);
    assert_eq!(
        driver.panel_text(),
        format!("Why Nf3?\n{}", expected.sentences.join("\n"))
    );
    driver.play_uci("g8f6").unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert!(driver.panel_text().starts_with("Your move Nf6\n"));
}

#[test]
fn why_before_any_move_is_absent_and_does_not_report_an_error() {
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    why(&mut driver);
    assert_eq!(driver.screen(), chess3d::retained::Screen::InGameMenu);
    assert_cleared(&driver);
    assert!(!driver.status_text().contains("error"));
}

const QUEEN_FEN: &str = "3r3k/8/8/8/8/8/8/3Q2K1 w - - 0 1";

fn assert_cleared(driver: &BoardDriver) {
    assert!(driver.panel_text().is_empty());
    let expected = if driver.screen() == Screen::Play {
        expected_play_marks(driver.board().unwrap().game())
    } else {
        Vec::new()
    };
    let actual: Vec<_> = driver
        .board_annotations()
        .into_iter()
        .map(|annotation| annotation.primitive)
        .collect();
    assert_eq!(actual, expected);
}

fn expected_play_marks(game: &ChessState) -> Vec<AnnotationPrimitive> {
    let palette = AnnotationPalette::bundled().unwrap();
    let mut marks = Vec::new();
    if let Some(mv) = game.last_move() {
        for square in [mv.from(), mv.to()] {
            marks.push(AnnotationPrimitive::Circle {
                centre: board_point(square, [0., 0.]),
                radius: 20.,
                thickness: Some(3.),
                colour: palette.last_move,
                segments: 64,
            });
        }
    }
    if let Some(king) = game.checked_king() {
        let corners = [[-0.45, -0.45], [0.45, -0.45], [0.45, 0.45], [-0.45, 0.45]];
        for index in 0..4 {
            marks.push(AnnotationPrimitive::Line {
                from: board_point(king, corners[index]),
                to: board_point(king, corners[(index + 1) % 4]),
                width: 4.,
                colour: palette.check,
            });
        }
    }
    marks
}

fn board_point(square: Square, offset: [f32; 2]) -> AnnotationPoint {
    AnnotationPoint::World(Vec3::new(
        f32::from(square.file) - 3.5 + offset[0],
        f32::from(square.rank) - 3.5 + offset[1],
        0.065,
    ))
}

fn show_queen_explanation(driver: &mut BoardDriver) -> String {
    driver.play_uci("d1d4").unwrap();
    why(driver);
    assert!(!driver.panel_text().is_empty());
    assert_explanation_arrows(driver);
    driver.panel_text().to_owned()
}

#[test]
fn why_restores_continued_moves_and_clears_the_previous_explanation() {
    let root = tempfile::tempdir().unwrap();
    let mut saved = playable(chess3d::rules::INITIAL_FEN);
    saved.open_store(root.path().to_path_buf());
    saved.play_uci("e2e4").unwrap();
    saved.play_uci("e7e5").unwrap();
    why(&mut saved);
    let expected = saved.panel_text().to_owned();
    let mut driver = playable(QUEEN_FEN);
    show_queen_explanation(&mut driver);
    driver.open_store(root.path().to_path_buf());
    driver.continue_game().unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
}

#[test]
fn why_survives_computer_takeback_with_the_computers_title() {
    use chess3d::{Side, retained::ComputerGame};
    let mut driver = playable(QUEEN_FEN);
    driver
        .set_computer(ComputerGame::new(Side::Onyx, 1, 42).unwrap())
        .unwrap();
    let expected = show_queen_explanation(&mut driver);
    assert!(expected.starts_with("Why Qd4+?\n"));
    driver.play_uci("h8g8").unwrap();
    driver.play_uci("d4d5").unwrap();
    why(&mut driver);
    assert!(!driver.panel_text().is_empty());
    assert_explanation_arrows(&driver);
    driver.undo().unwrap();
    assert_cleared(&driver);
    assert_eq!(driver.board().unwrap().game().record().1, ["d1d4"]);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
}

#[test]
fn why_survives_white_humans_takeback_after_the_reply() {
    use chess3d::{Side, retained::ComputerGame};
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    driver
        .set_computer(ComputerGame::new(Side::Ivory, 1, 42).unwrap())
        .unwrap();
    for uci in ["e2e4", "e7e5", "g1f3", "b8c6"] {
        driver.play_uci(uci).unwrap();
    }
    why(&mut driver);
    assert!(driver.panel_text().starts_with("Why Nc6?\n"));
    driver.undo().unwrap();
    assert_cleared(&driver);
    assert_eq!(driver.board().unwrap().game().record().1, ["e2e4", "e7e5"]);
    why(&mut driver);
    assert!(driver.panel_text().starts_with("Why e5?\n"));
}

#[test]
fn why_restores_saved_moves_after_restart_load_and_continue() {
    let root = tempfile::tempdir().unwrap();
    let mut driver = playable(QUEEN_FEN);
    driver.open_store(root.path().to_path_buf());
    let expected = show_queen_explanation(&mut driver);
    let game = driver.board().unwrap().game().clone();
    driver.save_game(1).unwrap();
    driver.restart().unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.screen(), chess3d::retained::Screen::InGameMenu);
    assert_cleared(&driver);
    key(&mut driver, "escape");
    show_queen_explanation(&mut driver);
    driver.load_game(1).unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
    assert_eq!(driver.board().unwrap().game(), &game);
    driver.show_title().unwrap();
    assert_cleared(&driver);
    driver.continue_game().unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
    assert_eq!(driver.board().unwrap().game(), &game);
    let mut reopened = playable(chess3d::rules::INITIAL_FEN);
    reopened.open_store(root.path().to_path_buf());
    reopened.continue_game().unwrap();
    assert_cleared(&reopened);
    why(&mut reopened);
    assert_eq!(reopened.panel_text(), expected);
}

#[test]
fn why_restores_the_humans_title_from_a_saved_computer_game() {
    use chess3d::{Side, retained::ComputerGame};
    let root = tempfile::tempdir().unwrap();
    let mut driver = playable(QUEEN_FEN);
    driver.open_store(root.path().to_path_buf());
    driver
        .set_computer(ComputerGame::new(Side::Ivory, 1, 42).unwrap())
        .unwrap();
    let expected = show_queen_explanation(&mut driver);
    assert!(expected.starts_with("Your move Qd4+\n"));
    driver.save_game(1).unwrap();
    driver.load_game(1).unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
}

#[test]
fn why_restores_imported_moves_with_the_exact_fen_pre_move_state() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("exports")).unwrap();
    let fen = "4k3/8/8/3pP3/8/8/8/R3K3 w - d6 0 17";
    let text = format!("[SetUp \"1\"]\n[FEN \"{fen}\"]\n17. exd6 *");
    std::fs::write(root.path().join("exports/moves.pgn"), text).unwrap();
    let mut expected = playable(fen);
    expected.play_uci("e5d6").unwrap();
    why(&mut expected);
    assert!(expected.panel_text().starts_with("White's move exd6\n"));
    let mut driver = playable(QUEEN_FEN);
    driver.open_store(root.path().to_path_buf());
    show_queen_explanation(&mut driver);
    driver.import_pgn_file("moves.pgn").unwrap();
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected.panel_text());
    assert_eq!(
        driver.board().unwrap().game(),
        expected.board().unwrap().game()
    );
    driver.undo().unwrap();
    assert_cleared(&driver);
    assert_eq!(driver.board().unwrap().game().to_fen(), fen);
    why(&mut driver);
    assert_eq!(driver.screen(), chess3d::retained::Screen::InGameMenu);
    assert_cleared(&driver);
}

#[test]
fn why_returns_to_the_finished_games_last_move_after_review() {
    use chess3d::retained::Screen;
    let mut driver = playable(QUEEN_FEN);
    let expected = show_queen_explanation(&mut driver);
    let game = driver.board().unwrap().game().clone();
    key(&mut driver, "escape");
    for name in ["end", "arrowup", "enter", "arrowdown", "enter"] {
        key(&mut driver, name);
    }
    assert_eq!(driver.screen(), Screen::GameOver);
    assert_eq!(driver.panel_text(), expected);
    click(&mut driver, [250., 455.]);
    assert_eq!(driver.screen(), Screen::Review);
    assert_cleared(&driver);
    click(&mut driver, [526., 140.]);
    assert_eq!(driver.review_cursor(), Some(0));
    assert_cleared(&driver);
    key(&mut driver, "escape");
    assert_eq!(driver.screen(), Screen::GameOver);
    assert_eq!(driver.board().unwrap().game(), &game);
    assert_cleared(&driver);
    why(&mut driver);
    assert_eq!(driver.panel_text(), expected);
}

fn seed_endgame_prerequisites(root: &std::path::Path) {
    seed_prerequisites(root, &["rules.check", "mates.ladder"]);
}

fn seed_prerequisites(root: &std::path::Path, ids: &[&str]) {
    use chess3d::teaching::Progress;
    use worldrunner::world::worldrunner_save::{
        ApplicationStore, SlotId, SlotMetadata, StoreLimits,
    };
    let mut progress = Progress::default();
    for id in ids {
        progress.completed_lessons.insert((*id).into());
    }
    let store = ApplicationStore::new(
        root.to_path_buf(),
        StoreLimits {
            payload_bytes: 2_097_152,
            label_bytes: 256,
            settings_bytes: 4096,
            value_bytes: 256,
            settings_entries: 16,
        },
    )
    .unwrap();
    store
        .write_slot(
            &SlotId::new("training-progress").unwrap(),
            progress.to_json().unwrap().as_bytes(),
            &SlotMetadata {
                label: "test".into(),
                payload_version: 1,
            },
        )
        .unwrap();
}

fn play(driver: &mut BoardDriver, uci: &str) {
    driver.queue().borrow_mut().clear();
    for point in chess3d::retained::training_move_pixels(uci, [800, 600]).unwrap() {
        click(driver, point);
    }
}

#[test]
fn queen_endgame_completes_by_synthetic_input() {
    let course = chess3d::teaching::Course::bundled().unwrap();
    let lesson = course
        .lesson("endgames.queen")
        .expect("queen endgame lesson");
    let root = tempfile::tempdir().unwrap();
    seed_endgame_prerequisites(root.path());
    let mut driver = fixture();
    driver.open_store(root.path().to_path_buf());
    for name in ["arrowdown", "arrowdown", "enter", "end", "enter"] {
        key(&mut driver, name);
    }
    assert_eq!(driver.screen(), chess3d::retained::Screen::Lesson);
    assert!(driver.panel_text().contains(&lesson.title));
    click(&mut driver, [240., 565.]);
    play(&mut driver, "e4g4");
    assert!(driver.panel_text().contains("Completed"));
    click(&mut driver, [240., 565.]);
    click(&mut driver, [240., 565.]);
    let before = driver.board().unwrap().game().clone();
    play(&mut driver, "g5g6");
    assert_eq!(driver.board().unwrap().game(), &before);
    assert!(driver.panel_text().contains("stalemate"));
    play(&mut driver, "f6f7");
    assert!(driver.panel_text().contains("Correct"));
    assert_eq!(driver.board().unwrap().game().repetition_history().len(), 3);
    play(&mut driver, "g5h5");
    assert!(driver.panel_text().contains("Completed"));
    click(&mut driver, [240., 565.]);
    assert_eq!(driver.screen(), chess3d::retained::Screen::Lessons);
    let progress = driver.progress().unwrap();
    assert!(progress.completed_lessons.contains("endgames.queen"));
    assert_eq!(progress.lessons["endgames.queen"].attempts, 4);
    assert_eq!(progress.lessons["endgames.queen"].completed_steps.len(), 4);
}

#[test]
fn italian_lesson_plays_deviations_and_castles_by_synthetic_input() {
    use chess3d::{PieceKind, Side, Square, teaching::Course};
    let course = Course::bundled().unwrap();
    let lesson = course.lesson("openings.italian").unwrap();
    let root = tempfile::tempdir().unwrap();
    seed_prerequisites(root.path(), &["openings.reasons"]);
    let mut driver = fixture();
    driver.open_store(root.path().to_path_buf());
    // Locked rows are excluded from keyboard focus; the Italian is the next open row.
    for name in [
        "arrowdown",
        "arrowdown",
        "enter",
        "home",
        "arrowdown",
        "enter",
    ] {
        key(&mut driver, name);
    }
    assert!(driver.panel_text().contains(&lesson.title));
    click(&mut driver, [240., 565.]);
    let before = driver.board().unwrap().game().clone();
    play(&mut driver, "f1b5");
    assert_eq!(driver.board().unwrap().game(), &before);
    assert!(driver.panel_text().contains("Spanish"));
    play(&mut driver, "f1c4");
    let board = driver.board().unwrap().game();
    assert_eq!(
        board.piece_at(Square::new(4, 6).unwrap()),
        Some((Side::Onyx, PieceKind::Bishop))
    );
    assert_eq!(board.side_to_move(), Side::Ivory);
    assert_eq!(board.repetition_history().len(), 3);
    assert!(driver.panel_text().contains("Correct"));
    play(&mut driver, "e1g1");
    assert!(driver.panel_text().contains("Completed"));
    click(&mut driver, [240., 565.]);
    click(&mut driver, [240., 565.]);
    for uci in ["c2c3", "d2d4", "c3d4"] {
        play(&mut driver, uci);
    }
    assert!(driver.panel_text().contains("Completed"));
    click(&mut driver, [240., 565.]);
    assert_eq!(driver.screen(), chess3d::retained::Screen::Lessons);
    let progress = driver.progress().unwrap();
    assert!(progress.completed_lessons.contains("openings.italian"));
    assert_eq!(progress.lessons["openings.italian"].attempts, 6);
}
