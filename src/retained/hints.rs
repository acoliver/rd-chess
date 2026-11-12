use super::{BoardDriver, Screen, computer::Reply};
use crate::{
    rules::{ChessState, LegalMove, MoveError},
    search::{Analysis, Limits, Search},
    teaching::{Budget, FactKind, explain_move},
};
use worldrunner::{
    scene::viewer::{
        RetainedHost, WorkCompletion, WorkFailure, WorkQueue, WorkQueueError, WorkSubmitError,
        WorkTicket,
    },
    ui::plan::ui::annotations::Annotation,
};

#[derive(Debug, thiserror::Error)]
pub(super) enum HintError {
    #[error("a hint is unavailable now")]
    Unavailable,
    #[error(transparent)]
    Queue(#[from] WorkQueueError),
    #[error(transparent)]
    Submit(#[from] WorkSubmitError),
    #[error(transparent)]
    Worker(#[from] WorkFailure),
    #[error(transparent)]
    Move(#[from] MoveError),
    #[error("hint search returned no move")]
    MissingMove,
    #[error("hint search returned an illegal move")]
    IllegalMove,
    #[error("hint ticket returned a computer move")]
    WrongReply,
    #[error("computer ticket returned a hint")]
    WrongMoveReply,
}

#[derive(Default)]
pub(super) struct Hints {
    generation: u64,
    level: u8,
    suggestion: Option<Suggestion>,
    pending: Option<Pending>,
    queue: Option<WorkQueue<Reply>>,
}
enum Pending {
    Requested,
    Searching {
        ticket: WorkTicket<Reply>,
        generation: u64,
    },
}
pub(super) struct Suggestion {
    chess_move: Option<LegalMove>,
    text: String,
}
impl Suggestion {
    fn analyze(state: &ChessState, cancelled: &dyn Fn() -> bool) -> Result<Self, HintError> {
        let analysis = Search::new(16_384).analyze_cancellable(
            state,
            Limits {
                nodes: 20_000,
                depth: Some(3),
            },
            cancelled,
        );
        Self::describe(state, &analysis)
    }
    fn describe(state: &ChessState, analysis: &Analysis) -> Result<Self, HintError> {
        let claims = state.draw_claims();
        let reason = if claims.threefold {
            Some("threefold repetition")
        } else if claims.fifty_move {
            Some("fifty-move rule")
        } else {
            None
        };
        if let Some(reason) = reason {
            return Ok(Self {
                chess_move: None,
                text: format!("You can claim a draw by {reason}."),
            });
        }
        if analysis.completed_depth == 0 {
            return Ok(Self {
                chess_move: None,
                text: format!(
                    "The search completed no iteration within its limits: depth 0, {} nodes. No move suggestion is available. This is not a proof of a tactical advantage.",
                    analysis.nodes
                ),
            });
        }
        Self::for_move(state, analysis)
    }
    fn for_move(state: &ChessState, analysis: &Analysis) -> Result<Self, HintError> {
        let chess_move = analysis.pv.first().copied().ok_or(HintError::MissingMove)?;
        let explanation = explain_move(
            state,
            chess_move,
            Budget {
                nodes: 10_000,
                depth: 2,
            },
        )?;
        let text = explanation.facts.iter().find_map(|fact| {
            // Missed opportunities and losses describe other moves, not advice.
            Some(match fact.kind {
                FactKind::Capture { .. } => "Look for a capture.",
                FactKind::Check | FactKind::Checkmate { .. } => "Look for a check.",
                FactKind::Promotion { .. } => "Look for a promotion.",
                FactKind::Castling { .. } => "Consider castling.",
                _ => return None,
            }.to_owned())
        }).unwrap_or_else(|| format!(
            "The search prefers a move within its limits: depth {}, {} nodes. This is not a proof of a tactical advantage.",
            analysis.completed_depth, analysis.nodes
        ));
        Ok(Self {
            chess_move: Some(chess_move),
            text,
        })
    }
}
impl BoardDriver {
    pub(super) fn hint_available(&self) -> bool {
        self.board.is_some()
            && matches!(self.screen(), Screen::Play | Screen::InGameMenu)
            && !self.game_ended()
            && !self.computer_turn()
            && !self.promotion_pending()
            && self.hints.pending.is_none()
    }
    pub(super) fn request_hint(&mut self) -> Result<(), HintError> {
        if !self.hint_available() {
            return Err(HintError::Unavailable);
        }
        self.hints.level = (self.hints.level + 1).min(3);
        if self.hints.suggestion.is_some() {
            self.show_hint();
        } else {
            self.clear_explanation();
            self.hints.pending = Some(Pending::Requested);
            self.interaction.announcement = Some("Analysing a hint.".into());
        }
        Ok(())
    }
    pub(super) fn play_queue(&self) -> Option<&WorkQueue<Reply>> {
        if let Some(computer) = &self.computer {
            computer.queue.as_ref()
        } else {
            self.hints.queue.as_ref()
        }
    }
    pub(super) fn ensure_play_queue(
        &mut self,
        host: &mut RetainedHost,
    ) -> Result<(), WorkQueueError> {
        if self.play_queue().is_none() {
            let queue = host.work_queue(1, 1)?;
            if let Some(computer) = &mut self.computer {
                computer.queue = Some(queue);
            } else {
                self.hints.queue = Some(queue);
            }
        }
        Ok(())
    }
    pub(super) fn advance_hint(&mut self, host: &mut RetainedHost) -> Result<(), HintError> {
        if !matches!(self.hints.pending, Some(Pending::Requested)) {
            return Ok(());
        }
        self.ensure_play_queue(host)?;
        let state = self.board.as_ref().expect("hint board").game().clone();
        let generation = self.hints.generation;
        let submitted = self
            .play_queue()
            .expect("initialized queue")
            .submit(move |cancel| Reply::Hint {
                generation,
                result: Suggestion::analyze(&state, &|| cancel.is_cancelled()),
            });
        match submitted {
            Ok(ticket) => self.hints.pending = Some(Pending::Searching { ticket, generation }),
            Err(WorkSubmitError::Full) => {}
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }
    pub(super) fn hint_completion(&self, completion: &WorkCompletion<Reply>) -> bool {
        matches!(&self.hints.pending, Some(Pending::Searching { ticket, generation })
            if *ticket == completion.ticket && *generation == self.hints.generation)
    }
    pub(super) fn accept_hint(
        &mut self,
        completion: WorkCompletion<Reply>,
    ) -> Result<(), HintError> {
        if !self.hint_completion(&completion) {
            return Ok(());
        }
        self.hints.pending = None;
        let Reply::Hint { generation, result } = completion.result? else {
            return Err(HintError::WrongReply);
        };
        if generation != self.hints.generation {
            return Ok(());
        }
        let suggestion = result?;
        if let Some(chess_move) = suggestion.chess_move
            && !self
                .board
                .as_ref()
                .expect("hint board")
                .game()
                .legal_moves()
                .contains(&chess_move)
        {
            return Err(HintError::IllegalMove);
        }
        self.hints.suggestion = Some(suggestion);
        self.show_hint();
        Ok(())
    }
    fn show_hint(&mut self) {
        let suggestion = self.hints.suggestion.as_ref().expect("analysed hint");
        let Some(mv) = suggestion.chess_move else {
            self.hints.level = 0;
            self.publish_hint(format!("Hint: {}", suggestion.text));
            return;
        };
        let from = super::announcements::square_name(mv.from());
        let text = match self.hints.level {
            1 => format!("Hint: {}", suggestion.text),
            2 => {
                let (_, kind) = self
                    .board
                    .as_ref()
                    .expect("hint board")
                    .game()
                    .piece_at(mv.from())
                    .expect("hint mover");
                format!(
                    "Hint: Consider the {}.",
                    super::announcements::piece_name(kind)
                )
            }
            _ => format!(
                "Hint: Try {from} to {}.",
                super::announcements::square_name(mv.to())
            ),
        };
        self.publish_hint(text);
    }
    fn publish_hint(&mut self, text: String) {
        let training = self.training.as_mut().expect("configured teaching UI");
        training.panel.clone_from(&text);
        training.emphasis.clear();
        self.interaction.announcement = Some(text);
    }
    pub(super) fn hint_status(&self) -> Option<String> {
        if self.hints.pending.is_some() {
            Some("Analysing a hint.".into())
        } else {
            self.hints
                .suggestion
                .as_ref()
                .map(|_| self.panel_text().to_owned())
        }
    }
    pub(super) fn hint_annotations(&self) -> Option<Vec<Annotation>> {
        let Some(mv) = self.hints.suggestion.as_ref()?.chess_move else {
            return Some(Vec::new());
        };
        let colour = self
            .training
            .as_ref()
            .expect("configured teaching UI")
            .palette
            .suggestion;
        Some(super::annotations::progressive_hint(
            mv,
            self.hints.level,
            colour,
        ))
    }
    pub(super) fn hint_changed(&mut self) {
        if let Some(Pending::Searching { ticket, .. }) = &self.hints.pending {
            self.play_queue()
                .expect("submitted hint queue")
                .cancel(ticket);
        }
        if self.interaction.announcement == self.hint_status() {
            self.interaction.announcement = None;
        }
        if self.hints.pending.is_some() || self.hints.suggestion.is_some() {
            self.clear_explanation();
        }
        self.hints.pending = None;
        self.hints.suggestion = None;
        self.hints.level = 0;
        self.hints.generation = self
            .hints
            .generation
            .checked_add(1)
            .expect("hint generation exhausted");
    }
}
