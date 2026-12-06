use super::BoardDriver;
use crate::{
    Square,
    rules::{LegalMove, MoveRefusal, PromotionPiece},
};
use std::collections::BTreeSet;
use worldrunner::{
    scene::{
        gpu::SceneView,
        viewer::{RetainedInput, RetainedPickHit, SceneObjectEdit},
    },
    simulation::{InputAction, PointerButton, PointerEvent, PointerWheel},
    ui::UiKey,
};

#[derive(Default)]
pub(super) struct Interaction {
    pub selected: Option<Square>,
    pub promotion: Vec<LegalMove>,
    pub cursor: Option<[f64; 2]>,
    pub primary: bool,
    pub announcement: Option<String>,
    /// Why the last click on a square could not move the selected piece there. Cleared by the
    /// next click and by any move.
    pub refusal: Option<String>,
    press: Option<Press>,
}
struct Press {
    origin: [f64; 2],
    previous: [f64; 2],
    dragged: bool,
    click_allowed: bool,
}
impl Interaction {
    pub fn cancel_pointer(&mut self) {
        self.press = None;
        self.cursor = None;
    }
    fn motion(&mut self, point: [f64; 2]) -> Option<[f64; 2]> {
        self.cursor = Some(point);
        let press = self.press.as_mut()?;
        let distance = (point[0] - press.origin[0]).hypot(point[1] - press.origin[1]);
        if !press.dragged && distance <= 6. {
            return None;
        }
        let previous = if press.dragged {
            press.previous
        } else {
            press.origin
        };
        press.dragged = true;
        press.previous = point;
        Some([point[0] - previous[0], point[1] - previous[1]])
    }
    fn button(&mut self, pressed: bool, click_allowed: bool) -> Option<[f64; 2]> {
        if pressed {
            if self.press.is_none() {
                self.press = self.cursor.map(|point| Press {
                    origin: point,
                    previous: point,
                    dragged: false,
                    click_allowed,
                });
            }
            None
        } else {
            self.press
                .take()
                .filter(|press| !press.dragged && press.click_allowed && click_allowed)
                .and(self.cursor)
        }
    }
}

impl BoardDriver {
    pub fn selected(&self) -> Option<Square> {
        self.interaction.selected
    }
    pub fn promotion_pending(&self) -> bool {
        !self.interaction.promotion.is_empty()
    }
    pub fn destinations(&self) -> BTreeSet<Square> {
        let Some(board) = &self.board else {
            return BTreeSet::new();
        };
        board
            .game()
            .legal_moves()
            .into_iter()
            .filter(|chess_move| Some(chess_move.from()) == self.selected())
            .map(LegalMove::to)
            .collect()
    }
    pub fn status_text(&self) -> String {
        let status = self.base_status_text();
        self.sounds
            .status(self.preferences.sound)
            .map_or(status.clone(), |warning| {
                if status.is_empty() {
                    warning.to_owned()
                } else {
                    format!("{status}\n{warning}")
                }
            })
    }

    fn base_status_text(&self) -> String {
        if let Some(status) = self.review_status()
            && self.pgn.message.is_none()
        {
            return status;
        }
        let error = self.storage.as_ref().and_then(|s| s.error.as_ref());
        let pgn = self.pgn.message.clone().or_else(|| {
            matches!(
                self.screen(),
                super::Screen::PgnImport | super::Screen::PgnGames
            )
            .then(|| self.pgn_location_text())
        });
        if let Some(message) = pgn {
            return error.map_or_else(
                || message.clone(),
                |error| {
                    format!(
                        "{message}
Storage error: {error}"
                    )
                },
            );
        }
        if let Some(error) = error {
            return format!("Storage error: {error}");
        }
        if matches!(
            self.screen(),
            super::Screen::Title
                | super::Screen::ComputerSetup
                | super::Screen::Settings
                | super::Screen::Appearance
                | super::Screen::Lessons
                | super::Screen::Puzzles
        ) {
            return String::new();
        }
        if let Some(error) = self.progress_error() {
            return format!("Storage error: {error}");
        }
        if let Some(result) = &self.menus.result {
            return result.clone();
        }
        if let Some(status) = self.computer_status().or_else(|| self.hint_status()) {
            return status;
        }
        self.board.as_ref().map_or_else(String::new, |board| {
            let status = super::status::status_text(board.game());
            match &self.interaction.refusal {
                Some(refusal) => format!("{refusal}\n{status}"),
                None => status,
            }
        })
    }
    pub fn exit_requested(&self) -> bool {
        self.exit
    }

    /// Routes synthetic and OS observations identically, with a host hit from the presented frame.
    pub fn handle_input(
        &mut self,
        input: &RetainedInput,
        view: Option<&SceneView>,
        hit: Option<RetainedPickHit>,
    ) -> Result<bool, String> {
        if let Some(view) = view {
            self.viewport = [view.viewport().width, view.viewport().height];
        }
        match input {
            RetainedInput::Focused(focused) => self.unfocused = !focused,
            RetainedInput::Resized(size) => {
                self.viewport = *size;
                self.view = None;
            }
            _ => {}
        }
        if self.select_all(input)? {
            return Ok(true);
        }
        if matches!(
            input,
            RetainedInput::PointerCancelled
                | RetainedInput::Focused(false)
                | RetainedInput::CursorLeft
                | RetainedInput::Resized(_)
        ) {
            self.interaction.cancel_pointer();
            self.route_pointer(PointerEvent::Cancel)?;
            return Ok(false);
        }
        if self.unfocused {
            return Ok(false);
        }
        self.sync_menu_ui()?;
        if let RetainedInput::Text(text) = input
            && let Some(ui) = &mut self.ui
        {
            let response = ui.text(text, self.viewport).map_err(|e| e.to_string())?;
            self.ui_actions(&response.actions, true)?;
            return Ok(response.consumed);
        }
        if let RetainedInput::Key {
            key,
            pressed,
            repeat,
            ..
        } = input
        {
            return self.key_input(key, *pressed, *repeat);
        }
        if let Some(InputAction::Pointer(pointer)) = input.simulation_action() {
            if self.route_pointer(pointer)? {
                self.interaction.cancel_pointer();
                return Ok(true);
            }
            self.board_pointer(pointer, view, hit)?;
        }
        Ok(false)
    }

    fn route_pointer(&mut self, pointer: PointerEvent) -> Result<bool, String> {
        if self.viewport.contains(&0) {
            return Ok(false);
        }
        let Some(ui) = &mut self.ui else {
            return Ok(false);
        };
        let response = ui
            .pointer(pointer, self.viewport)
            .map_err(|e| e.to_string())?;
        self.ui_actions(&response.actions, true)?;
        Ok(response.consumed)
    }

    fn board_pointer(
        &mut self,
        pointer: PointerEvent,
        view: Option<&SceneView>,
        hit: Option<RetainedPickHit>,
    ) -> Result<(), String> {
        match pointer {
            PointerEvent::Moved(point) => {
                if let Some(delta) = self.interaction.motion(point)
                    && let Some(camera) = &mut self.camera
                {
                    camera.orbit.drag(
                        delta,
                        worldrunner::scene::gpu::Viewport {
                            width: self.viewport[0],
                            height: self.viewport[1],
                        },
                    );
                    camera.dirty = true;
                }
            }
            PointerEvent::Button {
                button: PointerButton::Left,
                pressed,
            } => {
                let click_allowed = self.board_input_allowed()
                    && hit.is_none_or(|picked| picked.generation == self.generation);
                if let Some(point) = self.interaction.button(pressed, click_allowed)
                    && let Some(view) = view
                {
                    self.click_square(self.clicked_square(view, point, hit))?;
                }
            }
            PointerEvent::Wheel(delta) => {
                if let Some(camera) = &mut self.camera {
                    camera.orbit.zoom(match delta {
                        PointerWheel::Lines(delta) => delta[1],
                        PointerWheel::Pixels(delta) => delta[1] / 40.,
                    });
                    camera.dirty = true;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn click_square(&mut self, square: Option<Square>) -> Result<(), String> {
        let Some(board) = &self.board else {
            return Ok(());
        };
        if self.game_ended() && !self.retry_active() {
            return Ok(());
        }
        self.interaction.refusal = None;
        let Some(square) = square else {
            return self.clear_selection();
        };
        if self.selected() == Some(square) {
            return self.clear_selection();
        }
        if board
            .game()
            .piece_at(square)
            .is_some_and(|(side, _)| side == board.game().side_to_move())
        {
            self.interaction.selected = Some(square);
            return Ok(());
        }
        let moves: Vec<_> = board
            .game()
            .legal_moves()
            .into_iter()
            .filter(|chess_move| {
                Some(chess_move.from()) == self.selected() && chess_move.to() == square
            })
            .collect();
        match moves.as_slice() {
            [] => {
                // The position is unchanged and the selection stays; only the reason is shown.
                let refusal = self
                    .selected()
                    .and_then(|from| board.game().refusal(from, square))
                    .map(MoveRefusal::sentence);
                self.interaction.refusal = refusal;
                Ok(())
            }
            [chess_move] => self.commit_move(*chess_move),
            _ => {
                self.interaction.promotion = moves;
                self.ui
                    .as_mut()
                    .expect("configured game UI")
                    .show_dialog(true)
                    .map_err(|e| e.to_string())
            }
        }
    }

    pub(super) fn promote(&mut self, index: usize) -> Result<(), String> {
        let promotion = [
            PromotionPiece::Queen,
            PromotionPiece::Rook,
            PromotionPiece::Bishop,
            PromotionPiece::Knight,
        ][index];
        let chess_move = self
            .interaction
            .promotion
            .iter()
            .find(|chess_move| chess_move.promotion() == Some(promotion))
            .copied()
            .ok_or("promotion choice without pending move")?;
        self.commit_move(chess_move)
    }

    pub(super) fn commit_move(&mut self, chess_move: LegalMove) -> Result<(), String> {
        if self.retry_active() {
            return self.review_move(chess_move);
        }
        if self.training_screen() {
            return self.submit_training_move(chess_move);
        }
        self.play_move(chess_move)
    }

    pub(super) fn play_move(&mut self, chess_move: LegalMove) -> Result<(), String> {
        let game = self.board.as_ref().expect("playable board").game();
        let capture = game.piece_at(chess_move.to()).is_some()
            || game.en_passant_square() == Some(chess_move.to());
        let castle = game
            .piece_at(chess_move.from())
            .is_some_and(|(_, kind)| kind == crate::PieceKind::King)
            && (i16::from(chess_move.from().file) - i16::from(chess_move.to().file)).abs() == 2;
        let board = self.board.as_mut().expect("playable board");
        let edits = board.play(chess_move).map_err(|e| e.to_string())?;
        let cue = match board.game().status() {
            crate::rules::GameStatus::Checkmate { .. } | crate::rules::GameStatus::Draw(_) => {
                super::sound::SoundCue::GameEnd
            }
            crate::rules::GameStatus::Ongoing { in_check: true, .. } => {
                super::sound::SoundCue::Check
            }
            crate::rules::GameStatus::Ongoing { .. } if capture => super::sound::SoundCue::Capture,
            crate::rules::GameStatus::Ongoing { .. } if castle => super::sound::SoundCue::Castle,
            crate::rules::GameStatus::Ongoing { .. } => super::sound::SoundCue::Move,
        };
        self.sounds.queue(cue, self.preferences.sound);
        self.enqueue_move(edits)
    }

    pub(super) fn enqueue_move(&mut self, mut edits: Vec<SceneObjectEdit>) -> Result<(), String> {
        self.interaction.announcement = None;
        self.interaction.refusal = None;
        self.menus.offer = None;
        if !self.training_screen() {
            self.review = None;
        }
        self.clear_explanation();
        self.refresh_last_move();
        self.pgn.message = None;
        self.computer_changed();
        self.clear_selection()?;
        edits.extend(self.markers.clear());
        self.pending.borrow_mut().push_back(edits);
        self.refresh_game_over()?;
        self.autosave();
        self.sync_menu_ui()
    }
    pub(super) fn clear_selection(&mut self) -> Result<(), String> {
        self.interaction.selected = None;
        self.interaction.refusal = None;
        self.interaction.promotion.clear();
        self.interaction.cancel_pointer();
        if let Some(ui) = &mut self.ui {
            ui.show_dialog(false).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn route_key(&mut self, key: &str, pressed: bool, repeat: bool) -> Result<bool, String> {
        if key == "home" && self.screen() == super::Screen::Play && !self.promotion_pending() {
            return Ok(false);
        }
        if self.screen() != super::Screen::SaveLabel
            && matches!(key, "escape" | "backspace" | "delete")
        {
            return Ok(false);
        }
        if let Some(ui) = &mut self.ui
            && !self.viewport.contains(&0)
            && ui
                .scroll_study_key(key, pressed, self.viewport)
                .map_err(|e| e.to_string())?
        {
            return Ok(true);
        }
        if let Some(ui_key) = ui_key(key)
            && let Some(ui) = &mut self.ui
            && !self.viewport.contains(&0)
        {
            let response = ui
                .key(ui_key, pressed, repeat, self.viewport)
                .map_err(|e| e.to_string())?;
            self.ui_actions(
                &response.actions,
                matches!(ui_key, UiKey::Enter | UiKey::Space),
            )?;
            return Ok(response.consumed);
        }
        Ok(false)
    }
    fn key_input(&mut self, key: &str, pressed: bool, repeat: bool) -> Result<bool, String> {
        if self.route_key(key, pressed, repeat)? {
            return Ok(true);
        }
        if !pressed || repeat {
            return Ok(false);
        }
        let undo_finished =
            self.screen() == super::Screen::GameOver && matches!(key, "u" | "backspace");
        if self.screen() != super::Screen::Play && key != "escape" && !undo_finished {
            return Ok(true);
        }
        match key {
            "escape" if self.screen() == super::Screen::ConfirmResign => {
                self.transition(super::Screen::InGameMenu)?;
            }
            "escape" if self.screen() == super::Screen::DrawOffer => {
                self.decline_draw()?;
            }
            "escape" if self.promotion_pending() || self.selected().is_some() => {
                self.clear_selection()?;
            }
            "escape"
                if matches!(
                    self.screen(),
                    super::Screen::PgnImport | super::Screen::PgnGames
                ) =>
            {
                self.pgn_back()?;
            }
            "escape" if self.board.is_some() => return self.escape_menu(),
            "escape" => self.exit = true,
            "u" | "backspace" if self.board.is_some() => {
                self.clear_selection()?;
                if self.undo_plies().is_ok() {
                    self.undo()?;
                }
            }
            "r" if self.board.is_some() => {
                self.restart()?;
                self.reset_camera();
            }
            "home" | "r" => self.reset_camera(),
            _ => {}
        }
        Ok(false)
    }
    pub(super) fn reset_camera(&mut self) {
        self.interaction.cancel_pointer();
        if let Some(camera) = &mut self.camera {
            camera.orbit.reset();
            camera.dirty = true;
        }
    }
}

fn ui_key(key: &str) -> Option<UiKey> {
    match key {
        "arrowleft" | "left" => Some(UiKey::Left),
        "arrowright" | "right" => Some(UiKey::Right),
        "backspace" => Some(UiKey::Backspace),
        "delete" => Some(UiKey::Delete),
        "escape" => Some(UiKey::Escape),
        "control" => Some(UiKey::Control),
        "alt" => Some(UiKey::Alt),
        "arrowup" | "up" => Some(UiKey::Up),
        "arrowdown" | "down" => Some(UiKey::Down),
        "home" => Some(UiKey::Home),
        "end" => Some(UiKey::End),
        "tab" => Some(UiKey::Tab),
        "shift" => Some(UiKey::Shift),
        "enter" => Some(UiKey::Enter),
        "space" => Some(UiKey::Space),
        _ => None,
    }
}
