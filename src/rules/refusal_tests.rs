use super::tests::{KIWIPETE, POSITION_3, POSITION_4, POSITION_5};
use super::*;

fn at(name: &str) -> Square {
    Square::new(name.as_bytes()[0] - b'a', name.as_bytes()[1] - b'1').unwrap()
}

fn refusal(fen: &str, from: &str, to: &str) -> Option<MoveRefusal> {
    ChessState::from_fen(fen).unwrap().refusal(at(from), at(to))
}

#[test]
fn legal_moves_new_selections_and_foreign_pieces_have_no_refusal() {
    assert_eq!(refusal(INITIAL_FEN, "e2", "e4"), None);
    assert_eq!(refusal(INITIAL_FEN, "g1", "f3"), None);
    // Clicking another of your own pieces selects it.
    assert_eq!(refusal(INITIAL_FEN, "e1", "d1"), None);
    // Only the side to move is explained.
    assert_eq!(refusal(INITIAL_FEN, "e7", "e5"), None);
    assert_eq!(refusal(INITIAL_FEN, "e4", "e5"), None);
}

#[test]
fn a_piece_outside_its_pattern_is_refused_for_the_pattern() {
    use MoveRefusal::Pattern;
    assert_eq!(
        refusal(INITIAL_FEN, "b1", "b3"),
        Some(Pattern(PieceKind::Knight))
    );
    assert_eq!(
        refusal(INITIAL_FEN, "e2", "d3"),
        Some(Pattern(PieceKind::Pawn))
    );
    assert_eq!(
        refusal(INITIAL_FEN, "e2", "e5"),
        Some(Pattern(PieceKind::Pawn))
    );
    let kings = "4k3/8/8/8/8/8/8/3K4 w - - 0 1";
    assert_eq!(refusal(kings, "d1", "d3"), Some(Pattern(PieceKind::King)));
    // Two files sideways is castling only from the king's home square.
    assert_eq!(refusal(kings, "d1", "f1"), Some(Pattern(PieceKind::King)));
    let rook = "4k3/8/8/8/8/8/8/R3K3 w - - 0 1";
    assert_eq!(refusal(rook, "a1", "b2"), Some(Pattern(PieceKind::Rook)));
}

#[test]
fn a_blocked_path_is_refused_as_blocked() {
    use MoveRefusal::Blocked;
    assert_eq!(
        refusal(INITIAL_FEN, "f1", "c4"),
        Some(Blocked(PieceKind::Bishop))
    );
    assert_eq!(
        refusal(INITIAL_FEN, "a1", "a3"),
        Some(Blocked(PieceKind::Rook))
    );
    assert_eq!(
        refusal(INITIAL_FEN, "d1", "d4"),
        Some(Blocked(PieceKind::Queen))
    );
    let pawn = "4k3/8/8/8/8/4p3/4P3/4K3 w - - 0 1";
    assert_eq!(refusal(pawn, "e2", "e3"), Some(Blocked(PieceKind::Pawn)));
    assert_eq!(refusal(pawn, "e2", "e4"), Some(Blocked(PieceKind::Pawn)));
}

#[test]
fn a_pinned_piece_leaving_the_pin_line_is_refused_as_pinned() {
    // The black queen on a5 pins the bishop on d2 to the king on e1.
    let diagonal = "4k3/8/8/q7/8/8/3B4/4K3 w - - 0 1";
    assert_eq!(
        refusal(diagonal, "d2", "e3"),
        Some(MoveRefusal::Pinned(PieceKind::Bishop))
    );
    // Along the pin line it may still move.
    assert_eq!(refusal(diagonal, "d2", "c3"), None);
    let file = "4k3/4r3/8/8/8/8/4N3/4K3 w - - 0 1";
    assert_eq!(
        refusal(file, "e2", "c3"),
        Some(MoveRefusal::Pinned(PieceKind::Knight))
    );
}

#[test]
fn the_king_cannot_step_into_check_or_next_to_the_other_king() {
    let kings = "8/8/8/8/3k4/8/3K4/8 w - - 0 1";
    assert_eq!(
        refusal(kings, "d2", "d3"),
        Some(MoveRefusal::LeavesKingInCheck(PieceKind::King))
    );
    let rook = "4k3/8/8/8/8/8/r7/4K3 w - - 0 1";
    assert_eq!(
        refusal(rook, "e1", "e2"),
        Some(MoveRefusal::LeavesKingInCheck(PieceKind::King))
    );
}

#[test]
fn a_move_that_leaves_check_standing_is_refused_as_not_resolving_it() {
    // The rook on a1 checks the king along the first rank; the pawn cannot help.
    let check = "4k3/8/8/8/8/8/3P4/r3K3 w - - 0 1";
    assert_eq!(
        refusal(check, "d2", "d3"),
        Some(MoveRefusal::DoesNotResolveCheck)
    );
}

#[test]
fn en_passant_that_uncovers_the_king_leaves_it_in_check() {
    let fen = "8/8/8/K2pP2r/8/8/8/4k3 w - d6 0 2";
    assert_eq!(
        refusal(fen, "e5", "d6"),
        Some(MoveRefusal::LeavesKingInCheck(PieceKind::Pawn))
    );
}

#[test]
fn castling_refusals_name_the_rule_that_forbids_it() {
    use CastlingRefusal::{InCheck, NoRight, PathAttacked, PathOccupied};
    let castle = |fen, to| refusal(fen, "e1", to);
    assert_eq!(
        castle("4k3/8/8/8/8/8/8/4K2R w - - 0 1", "g1"),
        Some(MoveRefusal::Castling(NoRight))
    );
    assert_eq!(
        castle("4k3/4r3/8/8/8/8/8/4K2R w K - 0 1", "g1"),
        Some(MoveRefusal::Castling(InCheck))
    );
    assert_eq!(
        castle("4k3/8/8/8/8/8/8/4KB1R w K - 0 1", "g1"),
        Some(MoveRefusal::Castling(PathOccupied))
    );
    assert_eq!(
        castle("4k3/8/8/8/8/8/8/R2QK3 w Q - 0 1", "c1"),
        Some(MoveRefusal::Castling(PathOccupied))
    );
    // The king does not cross b1, but the rook does, so b1 must be empty too.
    assert_eq!(
        castle("4k3/8/8/8/8/8/8/RN2K3 w Q - 0 1", "c1"),
        Some(MoveRefusal::Castling(PathOccupied))
    );
    // The rook on f2 attacks f1, which the king would cross.
    assert_eq!(
        castle("4k3/8/8/8/8/8/5r2/4K2R w K - 0 1", "g1"),
        Some(MoveRefusal::Castling(PathAttacked))
    );
    // The queenside b-file square may be attacked; only d1 and c1 are crossed.
    assert_eq!(castle("4k3/8/8/8/8/8/1r6/R3K3 w Q - 0 1", "c1"), None);
    assert_eq!(
        castle("4k3/8/8/8/8/8/3r4/R3K3 w Q - 0 1", "c1"),
        Some(MoveRefusal::Castling(PathAttacked))
    );
}

#[test]
fn every_sentence_names_its_reason() {
    let pinned = MoveRefusal::Pinned(PieceKind::Bishop).sentence();
    assert!(pinned.contains("bishop is pinned"), "{pinned}");
    let into_check = MoveRefusal::LeavesKingInCheck(PieceKind::King).sentence();
    assert!(into_check.contains("into check"), "{into_check}");
    let attacked = MoveRefusal::Castling(CastlingRefusal::PathAttacked).sentence();
    assert!(attacked.contains("attacked square"), "{attacked}");
    let knight = MoveRefusal::Pattern(PieceKind::Knight).sentence();
    assert!(
        knight.starts_with("The knight cannot move there"),
        "{knight}"
    );
}

/// Over whole positions: a move of the side to move gets a reason exactly when it is not legal.
#[test]
fn every_illegal_attempt_gets_a_reason_and_no_legal_move_does() {
    for fen in [INITIAL_FEN, KIWIPETE, POSITION_3, POSITION_4, POSITION_5] {
        let state = ChessState::from_fen(fen).unwrap();
        let legal = state.legal_moves();
        let side = state.side_to_move();
        for from in (0..64).map(|i| Square::new(i % 8, i / 8).unwrap()) {
            if state.piece_at(from).is_none_or(|(owner, _)| owner != side) {
                continue;
            }
            for to in (0..64).map(|i| Square::new(i % 8, i / 8).unwrap()) {
                let own = state.piece_at(to).is_some_and(|(owner, _)| owner == side);
                let is_legal = legal.iter().any(|m| m.from() == from && m.to() == to);
                assert_eq!(
                    state.refusal(from, to).is_some(),
                    !is_legal && !own && from != to,
                    "{fen}: {from:?} to {to:?}"
                );
            }
        }
    }
}
