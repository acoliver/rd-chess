#![cfg(feature = "viewer")]
use chess3d::{
    CameraPreset,
    retained::{BoardDriver, RetainedBoard, viewer_options},
    rules::ChessState,
};
use worldrunner::scene::viewer::{KeyCode, LogicalKey, RetainedInput};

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
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
    why(&mut driver);
    assert!(driver.panel_text().is_empty());
    key(&mut driver, "escape");
    driver.play_uci("e7e5").unwrap();
    why(&mut driver);
    driver.restart().unwrap();
    why(&mut driver);
    assert!(driver.panel_text().is_empty());
    key(&mut driver, "escape");
    driver.play_uci("e2e4").unwrap();
    why(&mut driver);
    driver.load_game(1).unwrap();
    why(&mut driver);
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
}

fn playable(fen: &str) -> BoardDriver {
    let board = RetainedBoard::new(ChessState::from_fen(fen).unwrap(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver
}

fn why(driver: &mut BoardDriver) {
    use worldrunner::scene::viewer::MouseButton;
    key(driver, "escape");
    for input in [
        RetainedInput::PointerMoved([400., 536.]),
        RetainedInput::Button {
            button: MouseButton::Left,
            pressed: true,
        },
        RetainedInput::Button {
            button: MouseButton::Left,
            pressed: false,
        },
    ] {
        driver.handle_input(&input, None, None).unwrap();
    }
}

#[test]
fn why_explains_a_two_player_hanging_queen_and_publishes_both_arrows() {
    use worldrunner::ui::plan::ui::annotations::AnnotationPrimitive;
    let mut driver = playable("3r3k/8/8/8/8/8/8/3Q2K1 w - - 0 1");
    driver.play_uci("d1d4").unwrap();
    why(&mut driver);
    assert!(driver.panel_text().starts_with("White's move Qd4+\n"));
    assert!(driver.panel_text().contains("queen on d4 hanging"));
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
    why(&mut driver);
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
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
    assert!(driver.panel_text().is_empty());
    why(&mut driver);
    assert!(driver.panel_text().starts_with("Your move Nf6\n"));
}

#[test]
fn why_before_any_move_is_absent_and_does_not_report_an_error() {
    let mut driver = playable(chess3d::rules::INITIAL_FEN);
    why(&mut driver);
    assert_eq!(driver.screen(), chess3d::retained::Screen::InGameMenu);
    assert!(driver.panel_text().is_empty());
    assert!(!driver.status_text().contains("error"));
}
