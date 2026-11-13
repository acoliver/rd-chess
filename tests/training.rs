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
    seed_prerequisites(root.path(), &["rules.check", "mates.ladder"]);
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
