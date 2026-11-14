#![deny(clippy::too_many_lines, clippy::too_many_arguments)]
use super::super::{Screen, ui::StudyState};
use super::{BoardDriver, Session, Setup, Step, TaskStatus};

impl BoardDriver {
    pub(in crate::retained) fn study_ui_state(&self) -> Option<StudyState> {
        let training = self.training.as_ref()?;
        let lessons = training
            .course
            .lessons()
            .iter()
            .map(|lesson| {
                let enabled = lesson
                    .requires
                    .iter()
                    .all(|id| training.progress.completed_lessons.contains(id));
                let mark = if training.progress.completed_lessons.contains(&lesson.id) {
                    "[done]"
                } else if enabled {
                    "[open]"
                } else {
                    "[locked]"
                };
                (format!("{mark} {}", lesson.title), enabled)
            })
            .collect();
        Some(StudyState {
            lessons,
            bands: band_labels(training),
            tactics: training
                .themes
                .iter()
                .enumerate()
                .map(|(index, theme)| {
                    let mark = if index == training.tactic {
                        "[x]"
                    } else {
                        "[ ]"
                    };
                    format!("{mark} {}", theme.name)
                })
                .collect(),
            note: training.choice_note(),
            panel: training.panel.clone(),
            emphasis: training.emphasis.clone(),
            controls: controls(training),
            why: training.last_move.is_some()
                && matches!(
                    self.screen(),
                    Screen::Play | Screen::InGameMenu | Screen::GameOver
                ),
        })
    }
    fn study_emphasis(&self) -> Vec<String> {
        let training = self.training.as_ref().expect("training");
        let positions = self
            .board()
            .map(super::super::RetainedBoard::game)
            .into_iter()
            .chain(training.last_move.as_ref().map(|(state, _)| state));
        let mut moves = training.feedback_moves.clone();
        for position in positions {
            moves.extend(
                position
                    .legal_moves()
                    .into_iter()
                    .map(|mv| position.to_san(mv).expect("legal teaching move")),
            );
        }
        moves.sort();
        moves.dedup();
        moves
    }
    pub(in crate::retained) fn refresh_training_panel(&mut self) {
        let training = self.training.as_mut().expect("training");
        training.refresh_annotations();
        let heading = match training.session.as_ref().expect("session") {
            Session::Lesson { runner, index } => {
                let lesson = &training.course.lessons()[*index];
                let text = match runner.step().expect("active step") {
                    Step::Explain { text, .. } => text,
                    Step::Task(task) => &task.text,
                };
                format!(
                    "{} ({}/{})\n{text}",
                    lesson.title,
                    runner.step_index() + 1,
                    lesson.steps.len()
                )
            }
            Session::Puzzle { puzzle, setup, .. } => {
                format!(
                    "Puzzle {} | {} | {}\n{}",
                    puzzle.id,
                    puzzle.rating,
                    crate::teaching::rating_band(puzzle.rating),
                    if matches!(setup, Setup::Ready) {
                        "Find the tactical continuation."
                    } else {
                        "Watch the opponent's setup move."
                    }
                )
            }
        };
        training.panel = [
            heading.as_str(),
            training.feedback.as_str(),
            training.hint.as_str(),
        ]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        let emphasis = self.study_emphasis();
        self.training.as_mut().expect("training").emphasis = emphasis;
    }
    pub(in crate::retained) fn clear_explanation(&mut self) {
        if let Some(training) = &mut self.training {
            training.annotations.clear();
            if training.session.is_none() {
                training.panel.clear();
            }
        }
    }
    pub(in crate::retained) fn refresh_last_move(&mut self) {
        let last_move = if self.training_screen() {
            None
        } else {
            self.board.as_ref().and_then(|board| {
                let (_, moves) = board.game().record();
                let uci = moves.last()?;
                let mut before = board.game().clone();
                before.undo().expect("recorded move has undo history");
                let chess_move = before
                    .parse_uci(uci)
                    .expect("recorded move is legal in its pre-move state");
                Some((before, chess_move))
            })
        };
        if let Some(training) = &mut self.training {
            training.last_move = last_move;
        }
    }
    pub(in crate::retained) fn explain_last_move(&mut self) -> Result<(), String> {
        if self.hint_status().is_some() {
            self.hint_changed();
        }
        let computer = self.computer_game();
        let training = self.training.as_mut().expect("training");
        if !training.panel.is_empty() && training.session.is_none() {
            training.panel.clear();
            training.annotations.clear();
            return Ok(());
        }
        let Some((state, mv)) = training.last_move.as_ref() else {
            return Ok(());
        };
        let computer_move = computer.is_some_and(|c| c.human() != state.side_to_move());
        let explain = if computer_move {
            crate::teaching::explain_reply
        } else {
            crate::teaching::explain_move
        };
        let explanation =
            explain(state, *mv, crate::teaching::Budget::default()).map_err(|e| e.to_string())?;
        let san = state.to_san(*mv).map_err(|e| e.to_string())?;
        let title = if computer_move {
            format!("Why {san}?")
        } else if computer.is_some() {
            format!("Your move {san}")
        } else {
            let side = super::super::status::side_name(state.side_to_move());
            format!("{side}'s move {san}")
        };
        training.panel = format!("{title}\n{}", explanation.sentences.join("\n"));
        training.emphasis = state
            .legal_moves()
            .into_iter()
            .map(|mv| state.to_san(mv).expect("legal reply alternative"))
            .collect();
        let annotations = self.explanation_annotations(
            explanation
                .alternative_line
                .as_ref()
                .and_then(|line| line.first().copied()),
            explanation.facts.iter().find_map(|fact| {
                matches!(
                    fact.kind,
                    crate::teaching::FactKind::HangingPiece { .. }
                        | crate::teaching::FactKind::Exchange {
                            gain: i32::MIN..=-1
                        }
                )
                .then(|| fact.line.get(1).copied())
                .flatten()
            }),
        );
        self.training.as_mut().expect("training").annotations = annotations;
        Ok(())
    }
}
fn band_labels(training: &super::Training) -> [String; 4] {
    [
        None,
        Some("under-1200"),
        Some("1200-1799"),
        Some("1800-plus"),
    ]
    .map(|band| {
        let (attempts, solved) = training
            .progress
            .bands
            .iter()
            .filter(|(key, _)| band.is_none_or(|band| key.as_str() == band))
            .fold((0, 0), |(a, s), (_, value)| {
                (a + value.attempts, s + value.solved)
            });
        format!(
            "{}: {solved} solved / {attempts} moves",
            band.unwrap_or("Next puzzle (all bands)")
        )
    })
}
fn controls(training: &super::Training) -> [bool; 5] {
    match &training.session {
        Some(Session::Lesson { runner, .. }) => [
            runner.step_index() > 0,
            runner
                .task()
                .is_none_or(|t| t.status() == &TaskStatus::Completed),
            runner
                .task()
                .is_some_and(|t| t.status() != &TaskStatus::Completed),
            true,
            true,
        ],
        Some(Session::Puzzle { setup, runner, .. }) => [
            false,
            true,
            matches!(setup, Setup::Ready) && runner.status() != &TaskStatus::Completed,
            matches!(setup, Setup::Ready),
            true,
        ],
        None => [false; 5],
    }
}
