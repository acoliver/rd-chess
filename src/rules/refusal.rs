//! Why a move the player tried is not allowed, for a short explanation in the game's status.

use super::board::{home_rank, index, offset, opposite};
use super::safety::Safety;
use super::{ChessState, PieceKind, Side, Square};

/// The reason a move by the side to move is not legal. The set is closed: every attempted move
/// that is not legal gets exactly one of these.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MoveRefusal {
    /// The piece never moves in that pattern.
    Pattern(PieceKind),
    /// The pattern is right, but a piece stands on the way (or, for a pawn, on the square ahead).
    Blocked(PieceKind),
    /// The piece is pinned to its king and the move leaves the line of the pin.
    Pinned(PieceKind),
    /// The move would leave the mover's king attacked; for the king itself, the target is attacked.
    LeavesKingInCheck(PieceKind),
    /// The king is in check and the move does not end it.
    DoesNotResolveCheck,
    /// A castling attempt that the rules forbid.
    Castling(CastlingRefusal),
}

/// Why a castle is not allowed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CastlingRefusal {
    /// The right is gone: the king or that rook has moved.
    NoRight,
    /// The king is in check.
    InCheck,
    /// A piece stands between the king and the rook.
    PathOccupied,
    /// The king would pass through or land on an attacked square.
    PathAttacked,
}

impl MoveRefusal {
    /// One sentence for the status line and the live announcement.
    pub fn sentence(self) -> String {
        match self {
            Self::Pattern(kind) => format!("The {} cannot move there: {}.", name(kind), hint(kind)),
            Self::Blocked(kind) => {
                format!(
                    "The {} cannot move there: a piece is in the way.",
                    name(kind)
                )
            }
            Self::Pinned(kind) => format!(
                "The {} is pinned to your king: moving it off that line would expose the king.",
                name(kind)
            ),
            Self::LeavesKingInCheck(PieceKind::King) => {
                "Your king cannot move into check: that square is attacked.".into()
            }
            Self::LeavesKingInCheck(_) => "That move would leave your king in check.".into(),
            Self::DoesNotResolveCheck => {
                "Your king is in check, and that move does not get it out of check.".into()
            }
            Self::Castling(reason) => match reason {
                CastlingRefusal::NoRight => {
                    "You cannot castle on that side: the king or that rook has already moved."
                }
                CastlingRefusal::InCheck => "You cannot castle while your king is in check.",
                CastlingRefusal::PathOccupied => {
                    "You cannot castle: a piece stands between the king and the rook."
                }
                CastlingRefusal::PathAttacked => {
                    "You cannot castle through check: the king would cross an attacked square."
                }
            }
            .into(),
        }
    }
}

fn name(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Pawn => "pawn",
        PieceKind::Knight => "knight",
        PieceKind::Bishop => "bishop",
        PieceKind::Rook => "rook",
        PieceKind::Queen => "queen",
        PieceKind::King => "king",
    }
}

fn hint(kind: PieceKind) -> &'static str {
    match kind {
        PieceKind::Pawn => "a pawn moves straight ahead and captures diagonally",
        PieceKind::Knight => "a knight moves two squares one way and one to the side",
        PieceKind::Bishop => "a bishop moves along diagonals",
        PieceKind::Rook => "a rook moves along ranks and files",
        PieceKind::Queen => "a queen moves along ranks, files and diagonals",
        PieceKind::King => "a king moves one square in any direction",
    }
}

/// What the geometry of an attempted move says before king safety is considered.
enum Shape {
    Refused(MoveRefusal),
    Castle { king_side: bool },
    Ordinary,
}

impl ChessState {
    /// Why moving the side to move's piece on `from` to `to` is not allowed. `None` when the move
    /// is legal, when `from` holds no piece of the side to move, or when `to` holds one (that is
    /// a new selection, not a move).
    pub fn refusal(&self, from: Square, to: Square) -> Option<MoveRefusal> {
        let (from_index, to_index) = (index(from)?, index(to)?);
        let mover = self.core.at(from_index)?;
        let side = self.core.side;
        if mover.side != side
            || from_index == to_index
            || self.core.at(to_index).is_some_and(|man| man.side == side)
        {
            return None;
        }
        if self
            .legal_moves()
            .iter()
            .any(|chess_move| chess_move.from() == from && chess_move.to() == to)
        {
            return None;
        }
        Some(match self.shape(mover.kind, from_index, to_index) {
            Shape::Refused(reason) => reason,
            Shape::Castle { king_side } => self.castling(king_side),
            Shape::Ordinary => self.unsafe_move(mover.kind, from_index),
        })
    }

    fn shape(&self, kind: PieceKind, from: u8, to: u8) -> Shape {
        let (files, ranks) = (
            i16::from(to & 7) - i16::from(from & 7),
            i16::from(to >> 4) - i16::from(from >> 4),
        );
        let fits = match kind {
            PieceKind::Pawn => return self.pawn_shape(from, to, files, ranks),
            PieceKind::Knight => {
                matches!((files.abs(), ranks.abs()), (1, 2) | (2, 1))
            }
            PieceKind::King => {
                if ranks == 0 && files.abs() == 2 && from == home_rank(self.core.side) * 16 + 4 {
                    return Shape::Castle {
                        king_side: files > 0,
                    };
                }
                files.abs() <= 1 && ranks.abs() <= 1
            }
            PieceKind::Bishop => files.abs() == ranks.abs(),
            PieceKind::Rook => files == 0 || ranks == 0,
            PieceKind::Queen => files == 0 || ranks == 0 || files.abs() == ranks.abs(),
        };
        if !fits {
            return Shape::Refused(MoveRefusal::Pattern(kind));
        }
        if matches!(kind, PieceKind::Knight | PieceKind::King) || self.clear(from, to) {
            Shape::Ordinary
        } else {
            Shape::Refused(MoveRefusal::Blocked(kind))
        }
    }

    /// Whether every square strictly between `from` and `to`, on one line, is empty.
    fn clear(&self, from: u8, to: u8) -> bool {
        let step = (i16::from(to >> 4) - i16::from(from >> 4)).signum() * 16
            + (i16::from(to & 7) - i16::from(from & 7)).signum();
        let mut cursor = offset(from, step);
        while let Some(location) = cursor.filter(|&location| location != to) {
            if self.core.at(location).is_some() {
                return false;
            }
            cursor = offset(location, step);
        }
        true
    }

    fn pawn_shape(&self, from: u8, to: u8, files: i16, ranks: i16) -> Shape {
        let forward = if self.core.side == Side::Ivory { 1 } else { -1 };
        let start = if self.core.side == Side::Ivory { 1 } else { 6 };
        let blocked = Shape::Refused(MoveRefusal::Blocked(PieceKind::Pawn));
        match (files.abs(), ranks * forward) {
            (0, 1) if self.core.at(to).is_some() => blocked,
            (0, 2) if from >> 4 == start => {
                if self.clear(from, to) && self.core.at(to).is_none() {
                    Shape::Ordinary
                } else {
                    blocked
                }
            }
            (0, 1) => Shape::Ordinary,
            (1, 1) if self.core.at(to).is_some() || self.core.ep == Some(to) => Shape::Ordinary,
            _ => Shape::Refused(MoveRefusal::Pattern(PieceKind::Pawn)),
        }
    }

    fn castling(&self, king_side: bool) -> MoveRefusal {
        let side = self.core.side;
        let rights = self.core.rights;
        let base = home_rank(side) * 16;
        let (has_right, between, crossed): (bool, &[u8], [u8; 2]) = if king_side {
            (rights.king_side(side), &[5, 6], [5, 6])
        } else {
            (rights.queen_side(side), &[1, 2, 3], [3, 2])
        };
        let enemy = opposite(side);
        let reason = if !has_right {
            CastlingRefusal::NoRight
        } else if self.core.in_check(side) {
            CastlingRefusal::InCheck
        } else if between
            .iter()
            .any(|file| self.core.at(base + file).is_some())
        {
            CastlingRefusal::PathOccupied
        } else if crossed
            .iter()
            .any(|file| self.core.attacked(base + file, enemy))
        {
            CastlingRefusal::PathAttacked
        } else {
            return MoveRefusal::LeavesKingInCheck(PieceKind::King);
        };
        MoveRefusal::Castling(reason)
    }

    /// The reason for a move whose geometry is right: it fails only on king safety.
    fn unsafe_move(&self, kind: PieceKind, from: u8) -> MoveRefusal {
        if kind == PieceKind::King {
            MoveRefusal::LeavesKingInCheck(PieceKind::King)
        } else if self.core.in_check(self.core.side) {
            MoveRefusal::DoesNotResolveCheck
        } else if Safety::new(&self.core).pins(from) {
            MoveRefusal::Pinned(kind)
        } else {
            // En passant that uncovers a rank attack on the king.
            MoveRefusal::LeavesKingInCheck(kind)
        }
    }
}
