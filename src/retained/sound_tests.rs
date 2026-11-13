use super::{BoardDriver, RetainedBoard, sound::SoundCue};
use crate::{CameraPreset, retained::viewer_options, rules::ChessState};

fn driver(fen: &str) -> BoardDriver {
    let board = RetainedBoard::new(ChessState::from_fen(fen).unwrap(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver
}

fn assert_cues(fen: &str, moves: &[&str], expected: &[SoundCue]) {
    let mut driver = driver(fen);
    for chess_move in moves {
        driver.play_uci(chess_move).unwrap();
    }
    assert_eq!(driver.sounds.pending_cues().collect::<Vec<_>>(), expected);
}

#[test]
fn committed_moves_select_move_capture_castle_check_and_game_end_cues() {
    assert_cues(crate::rules::INITIAL_FEN, &["e2e4"], &[SoundCue::Move]);
    assert_cues(
        "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1",
        &["e4d5"],
        &[SoundCue::Capture],
    );
    assert_cues(
        "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
        &["e1g1"],
        &[SoundCue::Castle],
    );
    assert_cues(
        "4k3/R7/8/8/8/8/8/4K3 w - - 0 1",
        &["a7e7"],
        &[SoundCue::Check],
    );
    assert_cues(
        crate::rules::INITIAL_FEN,
        &["f2f3", "e7e5", "g2g4", "d8h4"],
        &[
            SoundCue::Move,
            SoundCue::Move,
            SoundCue::Move,
            SoundCue::GameEnd,
        ],
    );
}

#[test]
fn sound_off_suppresses_cues_and_persists_across_settings_reload() {
    let root = tempfile::tempdir().unwrap();
    let mut first = driver(crate::rules::INITIAL_FEN);
    first.open_store(root.path().to_path_buf());
    let mut settings = first.settings();
    settings.sound = false;
    first.set_settings(settings).unwrap();
    first.play_uci("e2e4").unwrap();
    assert_eq!(first.sounds.pending_cues().count(), 0);

    let mut restarted = driver(crate::rules::INITIAL_FEN);
    restarted.open_store(root.path().to_path_buf());
    assert!(!restarted.settings().sound);
    restarted.play_uci("e2e4").unwrap();
    assert_eq!(restarted.sounds.pending_cues().count(), 0);
}
