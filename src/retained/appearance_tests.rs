use super::{BoardDriver, RetainedBoard, Screen, menus::MenuAction, viewer_options};
use crate::{CameraPreset, appearance::AppearanceStyle, rules::ChessState};

fn driver() -> BoardDriver {
    let board = RetainedBoard::new(ChessState::initial(), 342).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Hero, [960, 720]);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver
}

#[test]
fn appearance_changes_keep_live_game_camera_and_identities_and_survive_reload() {
    let root = tempfile::tempdir().unwrap();
    let slot = root.path().join("slot-current.rds");
    let mut game = driver();
    game.open_store(root.path().to_path_buf());
    game.play_uci("e2e4").unwrap();
    let saved = std::fs::read(&slot).unwrap();
    let position = game.board().unwrap().position();
    let ids = game.board().unwrap().identities().clone();
    let camera = game.camera_pose();

    game.escape_menu().unwrap();
    game.menu_action(MenuAction::Settings).unwrap();
    game.menu_action(MenuAction::Appearance).unwrap();
    assert_eq!(game.screen(), Screen::Appearance);
    game.menu_action(MenuAction::BoardStyle(AppearanceStyle::Walnut))
        .unwrap();
    assert_eq!(game.settings().appearance.pieces, AppearanceStyle::Classic);
    game.menu_action(MenuAction::PieceStyle(AppearanceStyle::Porcelain))
        .unwrap();
    assert_eq!(game.settings().appearance.board, AppearanceStyle::Walnut);
    game.menu_action(MenuAction::Back).unwrap();
    game.menu_action(MenuAction::Back).unwrap();
    assert_eq!(game.screen(), Screen::InGameMenu);
    game.menu_action(MenuAction::Resume).unwrap();

    assert_eq!(game.camera_pose(), camera);
    assert_eq!(game.board().unwrap().position(), position);
    assert_eq!(game.board().unwrap().identities(), &ids);
    assert_eq!(std::fs::read(slot).unwrap(), saved);
    assert_eq!(game.board().unwrap().objects().len(), 4 + 32);
    game.play_uci("e7e5").unwrap();
    let position = game.board().unwrap().position();

    let mut restarted = driver();
    restarted.open_store(root.path().to_path_buf());
    assert_eq!(restarted.settings().appearance, game.settings().appearance);
    restarted.continue_game().unwrap();
    assert_eq!(restarted.board().unwrap().position(), position);
}
