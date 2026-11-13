use super::*;
use crate::retained::persistence::SavedMode;

/// White plays a quiet king move, Black puts the queen en prise on d5, White's rook takes it.
const BLACK_BLUNDER: &str = "3qk3/8/8/R7/8/8/8/4K3 w - - 0 1";

fn two_player() -> (BoardDriver, RetainedHost) {
    let board = RetainedBoard::new(ChessState::from_fen(BLACK_BLUNDER).unwrap(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let host = RetainedHost::new(board.scene().clone(), options.clone()).unwrap();
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    for uci in ["e1e2", "d8d5", "a5d5"] {
        driver.play_uci(uci).unwrap();
    }
    driver.finish("Draw by agreement".into()).unwrap();
    (driver, host)
}
fn analyze_all(driver: &mut BoardDriver, host: &mut RetainedHost) {
    let start = Instant::now();
    loop {
        let progress = driver.review.as_ref().unwrap().progress;
        if progress.completed == progress.total {
            break;
        }
        assert!(start.elapsed() < Duration::from_mins(2), "review stalled");
        driver.advance_review(host).unwrap();
        wait(driver);
    }
    driver.sync_menu_ui().unwrap();
}

#[test]
fn a_two_player_review_defaults_to_white_and_switches_to_black_moments() {
    let (mut driver, mut host) = two_player();
    open(&mut driver);
    assert_eq!(driver.review_ui_state().side, Some(Side::Ivory));
    analyze_all(&mut driver, &mut host);
    assert!(driver.status_text().contains("White's side"));
    let white = driver.review_report().unwrap().clone();
    assert!(
        white.moments.iter().all(|moment| moment.ply != 2),
        "White's review teaches Black's move: {:?}",
        white.moments
    );
    driver.handle_review_action(MenuAction::ReviewSide).unwrap();
    assert_eq!(driver.review_ui_state().side, Some(Side::Onyx));
    analyze_all(&mut driver, &mut host);
    assert!(driver.status_text().contains("Black's side"));
    let black = driver.review_report().unwrap();
    assert_eq!(black.moments.len(), 1);
    let moment = &black.moments[0];
    assert_eq!(moment.ply, 2);
    assert_eq!(moment.label, Label::Blunder);
    assert_eq!(moment.position_before.side_to_move(), Side::Onyx);
    assert!(driver.review_ui_state().moments[0].starts_with("Move 2: blunder"));
    driver.handle_review_action(MenuAction::ReviewSide).unwrap();
    analyze_all(&mut driver, &mut host);
    assert_eq!(driver.review_report().unwrap(), &white);
}

#[test]
fn switching_mid_analysis_drops_the_old_side_s_work() {
    let (mut fresh, mut fresh_host) = two_player();
    open(&mut fresh);
    fresh.handle_review_action(MenuAction::ReviewSide).unwrap();
    analyze_all(&mut fresh, &mut fresh_host);
    let expected = fresh.review_report().unwrap().clone();

    let (mut driver, mut host) = two_player();
    open(&mut driver);
    driver.advance_review(&mut host).unwrap();
    assert!(driver.review_pending(), "White's first ply is in flight");
    driver.handle_review_action(MenuAction::ReviewSide).unwrap();
    assert!(!driver.review_pending());
    assert_eq!(driver.review.as_ref().unwrap().progress.completed, 0);
    analyze_all(&mut driver, &mut host);
    assert_eq!(driver.review_report().unwrap(), &expected);
}

#[test]
fn a_computer_game_review_offers_no_side_choice() {
    let (mut driver, _) = two_player();
    open(&mut driver);
    driver.review.as_mut().unwrap().payload.mode = SavedMode::Computer {
        human: Side::Ivory,
        level: 1,
    };
    assert_eq!(driver.review_ui_state().side, None);
    assert!(driver.handle_review_action(MenuAction::ReviewSide).is_err());
    assert_eq!(driver.review.as_ref().unwrap().learner, Side::Ivory);
}
