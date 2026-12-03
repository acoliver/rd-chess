//! Required windowless audio playback acceptance. Missing adapters fail, never skip.
#![cfg(feature = "viewer")]
use chess3d::{
    CameraPreset,
    retained::{
        BoardDriver, RetainedBoard, SoundCue, capture_frame, persistence::GameSettings,
        viewer_options,
    },
    rules::ChessState,
};
use std::{cell::RefCell, rc::Rc, time::Duration};
use worldrunner::scene::viewer::{
    RetainedDriver, RetainedEvent, RetainedEventHost, RetainedHost, RetainedTick, VoiceHandle,
};

#[derive(Default)]
struct RecordingDriver {
    board: BoardDriver,
    finished: Rc<RefCell<Vec<VoiceHandle>>>,
    playing: Rc<RefCell<Vec<(VoiceHandle, SoundCue)>>>,
}

impl RetainedDriver for RecordingDriver {
    fn update(&mut self, host: &mut RetainedHost, tick: &RetainedTick) -> Result<(), String> {
        self.board.update(host, tick)?;
        *self.playing.borrow_mut() = self.board.playing_sounds();
        Ok(())
    }

    fn event(
        &mut self,
        host: &mut RetainedEventHost<'_>,
        event: &RetainedEvent,
    ) -> Result<(), String> {
        if let RetainedEvent::AudioFinished { voice } = event {
            self.finished.borrow_mut().push(voice.clone());
        }
        self.board.event(host, event)?;
        *self.playing.borrow_mut() = self.board.playing_sounds();
        Ok(())
    }
}

fn assert_move_plays_to_completion(fen: &str, chess_move: &str, expected_cue: SoundCue) {
    let board = RetainedBoard::new(ChessState::from_fen(fen).unwrap(), 342).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let host = RetainedHost::new(board.scene().clone(), options).unwrap();
    let mut driver = RecordingDriver {
        board: BoardDriver::with_board(board),
        ..RecordingDriver::default()
    };
    driver.board.play_uci(chess_move).unwrap();
    let finished = driver.finished.clone();
    let playing = driver.playing.clone();
    let queue = driver.board.queue();
    let inbox = driver.board.captures();
    let mut run = host
        .windowless(&mut driver, None)
        .expect("audio acceptance requires a device, never skips");

    capture_frame(&mut run, &queue, &inbox).unwrap();
    assert_eq!(
        run.host_mut().audio().status(),
        worldrunner::scene::viewer::AudioStatus::Unavailable(
            worldrunner::scene::viewer::AudioUnavailable::NullDevice
        )
    );
    let started = playing.borrow().clone();
    assert_eq!(started.len(), 1, "the committed move starts one cue");
    let (voice, cue) = &started[0];
    assert_eq!(*cue, expected_cue);

    run.advance_time(Duration::from_secs(2)).unwrap();
    run.poll().unwrap();

    assert_eq!(finished.borrow().as_slice(), std::slice::from_ref(voice));
    assert!(
        playing.borrow().is_empty(),
        "AudioFinished removes the voice from the active playback list"
    );
    run.shutdown().unwrap();
}

#[test]
fn required_gpu_windowless_moves_finish_quiet_capture_castle_and_checkmate_clips() {
    assert_move_plays_to_completion(chess3d::rules::INITIAL_FEN, "e2e4", SoundCue::Move);
    assert_move_plays_to_completion(
        "4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1",
        "e4d5",
        SoundCue::Capture,
    );
    assert_move_plays_to_completion(
        "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
        "e1g1",
        SoundCue::Castle,
    );
    assert_move_plays_to_completion(
        "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq g3 0 2",
        "d8h4",
        SoundCue::GameEnd,
    );
}

#[test]
fn required_gpu_sound_off_survives_settings_reload_and_plays_nothing() {
    let root = tempfile::tempdir().unwrap();
    let board = RetainedBoard::new(ChessState::initial(), 342).unwrap();
    let mut first = BoardDriver::with_board(board);
    first.open_store(root.path().to_path_buf());
    first
        .set_settings(GameSettings {
            sound: false,
            ..first.settings()
        })
        .unwrap();

    let board = RetainedBoard::new(ChessState::initial(), 342).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, [800, 600]);
    let host = RetainedHost::new(board.scene().clone(), options).unwrap();
    let mut driver = RecordingDriver {
        board: BoardDriver::with_board(board),
        ..RecordingDriver::default()
    };
    driver.board.open_store(root.path().to_path_buf());
    assert!(!driver.board.settings().sound);
    driver.board.play_uci("e2e4").unwrap();
    let finished = driver.finished.clone();
    let queue = driver.board.queue();
    let inbox = driver.board.captures();
    let mut run = host
        .windowless(&mut driver, None)
        .expect("audio acceptance requires a device, never skips");

    capture_frame(&mut run, &queue, &inbox).unwrap();
    run.advance_time(Duration::from_secs(2)).unwrap();
    run.poll().unwrap();
    assert!(
        finished.borrow().is_empty(),
        "sound-off must not play a clip"
    );
    run.shutdown().unwrap();
}
