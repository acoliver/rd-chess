use super::{BoardDriver, RetainedBoard};
use crate::rules::ChessState;
use std::{error::Error, path::PathBuf};

fn title_driver(root: PathBuf) -> Result<BoardDriver, Box<dyn Error>> {
    let mut driver = BoardDriver::with_board(RetainedBoard::new(ChessState::initial(), 342)?);
    driver.open_store(root);
    driver.show_title()?;
    Ok(driver)
}

/// Starts the Chess title screen in the engine's Android viewer.
#[cfg(target_os = "android")]
pub fn run_android_title(
    app: winit::platform::android::activity::AndroidApp,
) -> Result<(), Box<dyn Error>> {
    use super::viewer_options;
    use crate::CameraPreset;
    use worldrunner::scene::viewer::{RetainedHost, ViewerStart};

    let root = app
        .internal_data_path()
        .ok_or("Android did not supply an app-private files directory")?;
    #[cfg(debug_assertions)]
    let trace = trace::TitleTrace::create(&root)?;
    let mut driver = title_driver(root)?;
    let scene = driver
        .board()
        .expect("title driver owns a board")
        .scene()
        .clone();
    let options = viewer_options(&scene, CameraPreset::Hero, [720, 1280]);
    let host = RetainedHost::new(scene, options)?;
    #[cfg(debug_assertions)]
    let mut driver = trace.with_driver(&mut driver);
    host.run(ViewerStart::android(app)?, &mut driver)?;
    Ok(())
}

#[cfg(all(target_os = "android", debug_assertions))]
#[path = "android_title_trace.rs"]
mod trace;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retained::Screen;

    #[test]
    fn android_start_shows_title_on_fresh_install() {
        let root = tempfile::tempdir().unwrap();
        let driver = title_driver(root.path().into()).unwrap();
        assert_eq!(driver.screen(), Screen::Title);
        assert!(!driver.can_continue());
        assert_eq!(
            driver.board().unwrap().game().to_fen(),
            ChessState::initial().to_fen()
        );
        assert!(!root.path().join("slot-current.rds").exists());
    }

    #[test]
    fn android_start_offers_continue_without_overwriting_current_game() {
        let root = tempfile::tempdir().unwrap();
        let mut driver = title_driver(root.path().into()).unwrap();
        driver.restart().unwrap();
        driver.play_uci("e2e4").unwrap();
        let current = root.path().join("slot-current.rds");
        let saved = std::fs::read(&current).unwrap();

        let next = title_driver(root.path().into()).unwrap();
        assert_eq!(next.screen(), Screen::Title);
        assert!(next.can_continue());
        assert_eq!(std::fs::read(current).unwrap(), saved);
    }
}
