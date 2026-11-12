use super::{BoardDriver, ComputerGame, RetainedBoard, Screen, viewer_options};
use crate::{CameraPreset, Side, rules::ChessState};
use std::time::{Duration, Instant};
use worldrunner::{
    scene::viewer::RetainedHost,
    ui::{UiAccessAction, UiAccessRequest},
};

const CAPTURE: &str = "6k1/8/8/8/8/8/q7/R5K1 w - - 0 1";

fn setup(fen: &str) -> (BoardDriver, RetainedHost) {
    let board = RetainedBoard::new(ChessState::from_fen(fen).unwrap(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let host = RetainedHost::new(board.scene().clone(), options.clone()).unwrap();
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    (driver, host)
}
fn press_hint(driver: &mut BoardDriver) {
    driver.semantic_update().unwrap();
    driver.transition(Screen::InGameMenu).unwrap();
    let update = driver.semantic_update().unwrap().unwrap();
    let hint = update
        .changed
        .iter()
        .find(|node| node.label == "Hint")
        .expect("game menu must offer Hint");
    assert!(hint.actions.contains(&UiAccessAction::Press));
    driver
        .accessibility_input(UiAccessRequest {
            target: hint.id,
            action: UiAccessAction::Press,
        })
        .unwrap();
}
fn finish_hint(driver: &mut BoardDriver, host: &mut RetainedHost) {
    driver.advance_hint(host).unwrap();
    let start = Instant::now();
    while driver.panel_text().is_empty() {
        driver.drain_computer().unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "hint never delivered"
        );
        std::thread::yield_now();
    }
}
fn wait_completion(
    driver: &BoardDriver,
) -> worldrunner::scene::viewer::WorkCompletion<super::computer::Reply> {
    let start = Instant::now();
    loop {
        if let Some(completion) = driver.play_queue().unwrap().try_recv() {
            return completion;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "hint search stalled"
        );
        std::thread::yield_now();
    }
}

#[test]
fn hint_capture_escalates_without_changing_position_and_clears_on_move() {
    use super::annotations::{arrow, ring};
    let (mut driver, mut host) = setup(CAPTURE);
    let before = driver.board().unwrap().game().clone();
    let mv = before.parse_uci("a1a2").unwrap();
    let colour = driver.training.as_ref().unwrap().palette.suggestion;
    for level in 1..=3 {
        press_hint(&mut driver);
        finish_hint(&mut driver, &mut host);
        assert_eq!(driver.screen(), Screen::Play);
        assert_eq!(driver.board().unwrap().game(), &before);
        match level {
            1 => {
                assert!(driver.panel_text().contains("capture"));
                assert!(!driver.panel_text().contains("a1"));
                assert!(!driver.panel_text().contains("a2"));
                assert!(driver.board_annotations().is_empty());
            }
            2 => assert_eq!(driver.board_annotations(), vec![ring(mv.from(), colour)]),
            _ => assert_eq!(
                driver.board_annotations(),
                vec![ring(mv.from(), colour), arrow(mv.from(), mv.to(), colour)]
            ),
        }
    }
    driver.play_uci("a1a2").unwrap();
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
}

#[test]
fn hint_quiet_position_uses_limited_search_wording() {
    let (mut driver, mut host) = setup(crate::rules::INITIAL_FEN);
    press_hint(&mut driver);
    finish_hint(&mut driver, &mut host);
    assert!(
        driver.panel_text().contains("search prefers"),
        "{}",
        driver.panel_text()
    );
    assert!(driver.panel_text().contains("depth"));
    assert!(driver.panel_text().contains("not a proof"));
    for file in b'a'..=b'h' {
        for rank in 1..=8 {
            assert!(
                !driver
                    .panel_text()
                    .contains(&format!("{}{rank}", char::from(file)))
            );
        }
    }
}

#[test]
fn hint_late_result_after_undo_is_discarded() {
    let (mut driver, mut host) = setup(crate::rules::INITIAL_FEN);
    driver.play_uci("e2e4").unwrap();
    press_hint(&mut driver);
    driver.advance_hint(&mut host).unwrap();
    let completion = wait_completion(&driver);
    assert!(driver.hint_completion(&completion));
    driver.undo().unwrap();
    assert!(!driver.hint_completion(&completion));
    driver.accept_hint(completion).unwrap();
    driver.drain_computer().unwrap();
    assert_eq!(driver.board().unwrap().game(), &ChessState::initial());
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
}

#[test]
fn hint_unavailable_during_computer_turn_and_after_game_over() {
    for fen in [crate::rules::INITIAL_FEN, "7k/6Q1/5K2/8/8/8/8/8 b - - 0 1"] {
        let (mut driver, mut host) = setup(fen);
        if fen == crate::rules::INITIAL_FEN {
            driver
                .set_computer(ComputerGame::new(Side::Onyx, 1, 42).unwrap())
                .unwrap();
            driver.advance_computer(&mut host);
            driver.transition(Screen::InGameMenu).unwrap();
        }
        let update = driver.semantic_update().unwrap().unwrap();
        assert!(
            update
                .changed
                .iter()
                .all(|node| node.label != "Hint" || !node.actions.contains(&UiAccessAction::Press))
        );
    }
}

#[test]
fn hint_live_status_announces_each_level_without_early_coordinates() {
    let (mut driver, mut host) = setup(CAPTURE);
    for expected in [
        "Hint: Look for a capture.",
        "Hint: rook on a1.",
        "Hint: Try a1 to a2.",
    ] {
        press_hint(&mut driver);
        finish_hint(&mut driver, &mut host);
        let update = driver.semantic_update().unwrap().unwrap();
        assert_eq!(
            update
                .announcements
                .iter()
                .map(|a| a.text.as_str())
                .collect::<Vec<_>>(),
            [expected]
        );
        assert!(
            update
                .changed
                .iter()
                .any(|node| node.label == expected && node.role == worldrunner::ui::UiRole::Status)
        );
        assert!(
            driver
                .semantic_update()
                .unwrap()
                .unwrap()
                .announcements
                .is_empty()
        );
    }
}

#[test]
fn hint_uses_the_computer_queue_on_the_humans_turn() {
    let (mut driver, mut host) = setup(CAPTURE);
    driver
        .set_computer(ComputerGame::new(Side::Ivory, 1, 42).unwrap())
        .unwrap();
    press_hint(&mut driver);
    finish_hint(&mut driver, &mut host);
    assert!(driver.computer.as_ref().unwrap().queue.is_some());
    assert!(driver.panel_text().contains("capture"));
    assert_eq!(driver.board().unwrap().game().to_fen(), CAPTURE);
    driver.play_uci("a1a2").unwrap();
    assert!(!driver.hint_available());
    assert!(driver.panel_text().is_empty());
    driver.advance_computer(&mut host);
    assert!(driver.computer_status().is_some());
}

#[test]
fn hint_late_results_after_move_restart_load_and_leaving_are_discarded() {
    for action in ["move", "restart", "load", "title", "lessons"] {
        let root = tempfile::tempdir().unwrap();
        let (mut driver, mut host) = setup(crate::rules::INITIAL_FEN);
        driver.open_store(root.path().to_path_buf());
        driver.save_game(1).unwrap();
        driver.play_uci("e2e4").unwrap();
        press_hint(&mut driver);
        driver.advance_hint(&mut host).unwrap();
        let completion = wait_completion(&driver);
        match action {
            "move" => driver.play_uci("e7e5").unwrap(),
            "restart" => driver.restart().unwrap(),
            "load" => driver.load_game(1).unwrap(),
            "title" => driver.show_title().unwrap(),
            "lessons" => driver
                .training_action(super::menus::MenuAction::Lesson(0))
                .unwrap(),
            _ => unreachable!(),
        }
        let before = driver.board().unwrap().game().clone();
        assert!(!driver.hint_completion(&completion), "{action}");
        driver.accept_hint(completion).unwrap();
        driver.drain_computer().unwrap();
        assert_eq!(driver.board().unwrap().game(), &before);
        if action != "lessons" {
            assert!(driver.panel_text().is_empty());
        }
        assert!(driver.board_annotations().is_empty());
        assert!(!driver.status_text().contains("Hint:"));
    }
}

fn key(driver: &mut BoardDriver, name: &str) {
    use worldrunner::scene::viewer::{KeyCode, LogicalKey, RetainedInput};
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
fn hint_menu_accepts_pointer_and_keyboard_activation() {
    use worldrunner::scene::viewer::{MouseButton, RetainedInput};
    for keyboard in [false, true] {
        let (mut driver, mut host) = setup(CAPTURE);
        key(&mut driver, "escape");
        if keyboard {
            key(&mut driver, "end");
            for _ in 0..5 {
                key(&mut driver, "tab");
            }
            key(&mut driver, "enter");
        } else {
            for input in [
                RetainedInput::PointerMoved([190., 536.]),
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
        assert_eq!(driver.screen(), Screen::Play);
        assert_eq!(driver.status_text(), "Analysing a hint.");
        finish_hint(&mut driver, &mut host);
        assert_eq!(driver.panel_text(), "Hint: Look for a capture.");
    }
}

#[test]
fn hint_admission_and_unavailability_return_typed_errors() {
    use super::hints::HintError;
    use worldrunner::scene::viewer::WorkSubmitError;
    let (mut driver, mut host) = setup(CAPTURE);
    driver.ensure_play_queue(&mut host).unwrap();
    drop(host);
    press_hint(&mut driver);
    let (_, mut replacement) = setup(CAPTURE);
    assert!(matches!(
        driver.advance_hint(&mut replacement),
        Err(HintError::Submit(WorkSubmitError::Closed))
    ));
    assert!(matches!(driver.request_hint(), Err(HintError::Unavailable)));
    driver.restart().unwrap();
    driver
        .set_computer(ComputerGame::new(Side::Onyx, 1, 42).unwrap())
        .unwrap();
    assert!(matches!(driver.request_hint(), Err(HintError::Unavailable)));
}

#[test]
fn hint_clearing_preserves_the_next_draw_offer_announcement() {
    let (mut driver, mut host) = setup(CAPTURE);
    press_hint(&mut driver);
    finish_hint(&mut driver, &mut host);
    driver.semantic_update().unwrap();
    driver
        .menu_action(super::menus::MenuAction::OfferDraw)
        .unwrap();
    let update = driver.semantic_update().unwrap().unwrap();
    assert_eq!(driver.screen(), Screen::DrawOffer);
    assert_eq!(update.announcements[0].text, "White offers a draw");
    assert!(driver.panel_text().is_empty());
    assert!(driver.board_annotations().is_empty());
}
