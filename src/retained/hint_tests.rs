use super::{BoardDriver, ComputerGame, RetainedBoard, Screen, viewer_options};
use crate::{CameraPreset, Side, Square, rules::ChessState, teaching::AnnotationPalette};
use glam::Vec3;
use std::time::{Duration, Instant};
use worldrunner::{
    scene::viewer::RetainedHost,
    ui::{
        UiAccessAction, UiAccessRequest,
        plan::ui::annotations::{AnnotationPoint, AnnotationPrimitive},
    },
};

const CAPTURE: &str = "6k1/8/8/8/8/8/q7/R5K1 w - - 0 1";

fn assert_play_marks(driver: &BoardDriver) {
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

fn assert_no_squares(text: &str) {
    for file in b'a'..=b'h' {
        for rank in 1..=8 {
            let square = format!("{}{rank}", char::from(file));
            assert!(!text.contains(&square), "early coordinate {square}: {text}");
        }
    }
}

#[test]
fn hint_fifty_move_claim_is_advice_without_a_move() {
    let (mut driver, mut host) = setup("4k3/8/8/8/8/8/8/R3K3 w - - 100 80");
    check_claim_hint(&mut driver, &mut host, "fifty-move rule");
}

#[test]
fn hint_threefold_claim_is_advice_without_a_move() {
    let (mut driver, mut host) = setup(crate::rules::INITIAL_FEN);
    for _ in 0..2 {
        for mv in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            driver.play_uci(mv).unwrap();
        }
    }
    assert!(driver.computer_game().is_none());
    check_claim_hint(&mut driver, &mut host, "threefold repetition");
}

fn check_claim_hint(driver: &mut BoardDriver, host: &mut RetainedHost, reason: &str) {
    let before = driver.board().unwrap().game().clone();
    for attempt in 0..4 {
        press_hint(driver);
        finish_hint(driver, host);
        let expected = format!("Hint: You can claim a draw by {reason}.");
        assert_eq!(driver.panel_text(), expected);
        assert_eq!(driver.status_text(), expected);
        let update = driver.semantic_update().unwrap().unwrap();
        if attempt == 0 {
            assert_eq!(update.announcements.len(), 1);
            assert_eq!(update.announcements[0].text, expected);
        } else {
            assert!(
                update.announcements.is_empty(),
                "unchanged advice is deduplicated"
            );
        }
        assert_no_squares(driver.panel_text());
        assert!(driver.board_annotations().is_empty());
        assert!(driver.claim_available());
        assert_eq!(driver.board().unwrap().game(), &before);
        assert!(driver.hint_available());
    }
    driver.restart().unwrap();
    assert!(driver.panel_text().is_empty());
    assert!(!driver.status_text().contains("Hint:"));
}

#[test]
fn hint_no_completed_iteration_is_limited_advice_without_a_move() {
    // Counter exhaustion prevents any root from completing a search iteration.
    let (mut driver, mut host) = setup("4k3/8/8/8/8/8/8/R3K3 b - - 0 4294967295");
    let before = driver.board().unwrap().game().clone();
    for _ in 0..4 {
        press_hint(&mut driver);
        finish_hint(&mut driver, &mut host);
        assert!(driver.panel_text().contains("completed no iteration"));
        assert!(driver.panel_text().contains("within its limits"));
        assert!(driver.panel_text().contains("depth 0"));
        assert!(driver.panel_text().contains("not a proof"));
        assert!(!driver.panel_text().contains("prefers"));
        assert_no_squares(driver.panel_text());
        assert!(driver.board_annotations().is_empty());
        assert_eq!(driver.status_text(), driver.panel_text());
        assert_eq!(driver.board().unwrap().game(), &before);
    }
}

fn hold_worker(driver: &BoardDriver) -> std::sync::mpsc::Sender<()> {
    use super::computer::Reply;
    use std::sync::mpsc;
    let (started, running) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    driver
        .play_queue()
        .unwrap()
        .submit(move |_| {
            started.send(()).unwrap();
            let _ = blocked.recv();
            Reply::Move {
                generation: 0,
                chess_move: None,
            }
        })
        .unwrap();
    running.recv().unwrap();
    release
}

#[test]
fn hint_retries_cancelled_queue_backpressure_then_computer_replies() {
    use super::computer::Reply;
    let (mut driver, mut host) = setup(CAPTURE);
    driver
        .set_computer(ComputerGame::new(Side::Ivory, 1, 42).unwrap())
        .unwrap();
    driver.ensure_play_queue(&mut host).unwrap();
    let release = hold_worker(&driver);
    let queue = driver.play_queue().unwrap();
    let cancelled = queue
        .submit(|_| -> Reply { panic!("cancelled queued work ran") })
        .unwrap();
    assert!(queue.cancel(&cancelled));
    press_hint(&mut driver);
    for _ in 0..3 {
        driver
            .advance_hint(&mut host)
            .expect("Full must wait for admission");
        assert_eq!(driver.status_text(), "Analysing a hint.");
        assert!(!driver.hint_available());
        assert!(driver.panel_text().is_empty());
    }
    release.send(()).unwrap();
    while driver.panel_text().is_empty() {
        driver.drain_computer().unwrap();
        driver.advance_hint(&mut host).unwrap();
        std::thread::yield_now();
    }
    assert_eq!(driver.panel_text(), "Hint: Look for a capture.");
    assert!(driver.board_annotations().is_empty());
    press_hint(&mut driver);
    assert_eq!(driver.panel_text(), "Hint: Consider the rook.");
    driver.play_uci("a1a2").unwrap();
    while driver.board().unwrap().game().side_to_move() == Side::Onyx {
        driver.advance_computer(&mut host);
        driver.drain_computer().unwrap();
        std::thread::yield_now();
    }
    assert_eq!(driver.board().unwrap().game().repetition_history().len(), 3);
    assert!(driver.panel_text().is_empty());
    assert!(!driver.status_text().contains("error"));
}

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
    let (mut driver, mut host) = setup("6k1/8/8/8/8/8/q7/R5K1 b - - 0 1");
    driver.play_uci("g8h8").unwrap();
    assert_play_marks(&driver);
    assert_eq!(driver.board_annotations().len(), 2);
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
    assert_play_marks(&driver);
}

#[test]
fn text_only_hint_replaces_check_marks_and_clearing_restores_them() {
    let (mut driver, mut host) = setup("6k1/8/8/8/8/8/q7/R5K1 b - - 0 1");
    driver.play_uci("a2a1").unwrap();
    assert_play_marks(&driver);
    let marks = driver.board_annotations();
    assert_eq!(marks.len(), 6);
    press_hint(&mut driver);
    finish_hint(&mut driver, &mut host);
    assert!(driver.board_annotations().is_empty());
    assert_no_squares(driver.panel_text());
    driver.hint_changed();
    assert!(driver.panel_text().is_empty());
    assert_play_marks(&driver);
    assert_eq!(driver.board_annotations(), marks);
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
    let before = driver.board().unwrap().game().clone();
    driver.play_uci("e7e5").unwrap();
    press_hint(&mut driver);
    driver.advance_hint(&mut host).unwrap();
    let completion = wait_completion(&driver);
    assert!(driver.hint_completion(&completion));
    driver.undo().unwrap();
    assert!(!driver.hint_completion(&completion));
    driver.accept_hint(completion).unwrap();
    driver.drain_computer().unwrap();
    assert_eq!(driver.board().unwrap().game(), &before);
    assert!(driver.panel_text().is_empty());
    assert_play_marks(&driver);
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
    for (level, expected) in [
        "Hint: Look for a capture.",
        "Hint: Consider the rook.",
        "Hint: Try a1 to a2.",
    ]
    .into_iter()
    .enumerate()
    {
        press_hint(&mut driver);
        finish_hint(&mut driver, &mut host);
        let update = driver.semantic_update().unwrap().unwrap();
        if level < 2 {
            assert_no_squares(driver.panel_text());
            assert_no_squares(&driver.status_text());
            for announcement in &update.announcements {
                assert_no_squares(&announcement.text);
            }
        }
        assert_eq!(driver.panel_text(), expected);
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
        driver.play_uci("e2e4").unwrap();
        driver.save_game(1).unwrap();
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
        assert_play_marks(&driver);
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
