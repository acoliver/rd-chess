//! Tactic themes the puzzle browser offers, derived from the loaded pack.
use super::{Puzzle, PuzzlePack};

/// Theme tags worth choosing by name, in display order. A tag appears in the
/// browser only when the pack holds a puzzle for it, so extending this table is
/// the only change a new theme needs.
const TACTICS: [(&str, &str); 10] = [
    ("fork", "Fork"),
    ("pin", "Pin"),
    ("skewer", "Skewer"),
    ("hangingPiece", "Hanging piece"),
    ("mateIn1", "Mate in 1"),
    ("mateIn2", "Mate in 2"),
    ("discoveredAttack", "Discovered attack"),
    ("backRankMate", "Back rank mate"),
    ("deflection", "Deflection"),
    ("advancedPawn", "Advanced pawn"),
];

/// One entry in the tactic choice. `tag` is `None` for the entry that matches every puzzle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PuzzleTheme {
    pub tag: Option<String>,
    pub name: String,
}

/// Display name for a theme tag. Tags without a known name display as themselves.
pub fn theme_name(tag: &str) -> &str {
    TACTICS
        .iter()
        .find(|(known, _)| *known == tag)
        .map_or(tag, |(_, name)| name)
}

/// The tactic choices for a pack: "All" first, then each known tactic that has a puzzle.
pub fn puzzle_themes(pack: &PuzzlePack) -> Vec<PuzzleTheme> {
    let all = PuzzleTheme {
        tag: None,
        name: "All".into(),
    };
    let present = TACTICS
        .iter()
        .filter(|(tag, _)| pack.puzzles().iter().any(|puzzle| puzzle.has_theme(tag)))
        .map(|(tag, name)| PuzzleTheme {
            tag: Some((*tag).into()),
            name: (*name).into(),
        });
    std::iter::once(all).chain(present).collect()
}

impl Puzzle {
    /// Whether the puzzle's space-separated `Themes` contain exactly this tag.
    pub fn has_theme(&self, tag: &str) -> bool {
        self.themes.split_whitespace().any(|theme| theme == tag)
    }
}
