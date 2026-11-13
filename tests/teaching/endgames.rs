#[path = "endgame_answers.rs"]
mod answers;

use chess3d::{
    PieceKind, Side, Square,
    rules::{ChessState, DrawReason, GameStatus},
    search::{Limits, Score, Search},
    teaching::{Course, MoveNode, Step, Task},
};
use std::{collections::HashMap, sync::atomic::AtomicBool};

fn tasks(id: &str) -> Vec<Task> {
    Course::bundled()
        .unwrap()
        .lesson(id)
        .unwrap()
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Task(task) => Some(task.clone()),
            Step::Explain { .. } => None,
        })
        .collect()
}

fn square(name: &str) -> Square {
    Square::new(name.as_bytes()[0] - b'a', name.as_bytes()[1] - b'1').unwrap()
}

fn has_safe_queen(state: &ChessState) -> bool {
    let pieces = state.to_position(0).pieces;
    let bare_defender = pieces
        .iter()
        .all(|piece| piece.side == Side::Ivory || piece.kind == PieceKind::King);
    let queen = pieces
        .iter()
        .find(|piece| piece.side == Side::Ivory && piece.kind == PieceKind::Queen);
    bare_defender
        && queen.is_some_and(|piece| {
            state.side_to_move() == Side::Onyx
                && !state.legal_moves().iter().any(|mv| mv.to() == piece.square)
        })
}

// This bounded reachability proof tries every defending move, not only the
// lesson's scripted reply. Success means an uncapturable queen or checkmate;
// stalemate, pawn loss and an exhausted horizon are failures, never a guessed win.
fn forces_queen(
    state: &mut ChessState,
    remaining: u8,
    memo: &mut HashMap<(u64, u8), bool>,
) -> bool {
    match state.status() {
        GameStatus::Checkmate { winner } => return winner == Side::Ivory,
        GameStatus::Draw(_) => return false,
        GameStatus::Ongoing { .. } => (),
    }
    if has_safe_queen(state) {
        return true;
    }
    if remaining == 0 {
        return false;
    }
    let key = (state.position_hash(), remaining);
    if let Some(&value) = memo.get(&key) {
        return value;
    }
    let attacking = state.side_to_move() == Side::Ivory;
    let mut moves = state.legal_moves();
    moves.sort_by_key(|mv| {
        (
            mv.promotion().is_none(),
            state.piece_at(mv.to()).is_none(),
            state.piece_at(mv.from()).unwrap().1 != PieceKind::Pawn,
            std::cmp::Reverse(mv.to().rank),
        )
    });
    let result = if attacking {
        moves.into_iter().any(|mv| {
            state.play(mv).unwrap();
            let won = forces_queen(state, remaining - 1, memo);
            state.undo().unwrap();
            won
        })
    } else {
        moves.into_iter().all(|mv| {
            state.play(mv).unwrap();
            let won = forces_queen(state, remaining - 1, memo);
            state.undo().unwrap();
            won
        })
    };
    memo.insert(key, result);
    result
}

fn verify_winning_nodes(
    state: &ChessState,
    nodes: &[MoveNode],
    solver_turn: bool,
    memo: &mut HashMap<(u64, u8), bool>,
) {
    for node in nodes {
        let mut after = state.clone();
        after.play(after.parse_uci(&node.uci).unwrap()).unwrap();
        if solver_turn {
            assert!(
                forces_queen(&mut after.clone(), 13, memo),
                "{} after {} does not force a safe queen within 13 plies",
                state.to_fen(),
                node.uci,
            );
        }
        verify_winning_nodes(&after, &node.next, !solver_turn, memo);
    }
}

#[test]
fn pawn_and_trade_solutions_keep_a_win_against_every_defence() {
    let mut memo = HashMap::new();
    for id in ["endgames.king-pawn", "endgames.square", "endgames.trade"] {
        for task in tasks(id).iter().filter(|task| task.side == Side::Ivory) {
            let state = ChessState::from_fen(&task.fen).unwrap();
            verify_winning_nodes(&state, &task.solutions, true, &mut memo);
        }
    }
}

fn analyze_move(state: &ChessState, uci: &str, depth: u8) -> Score {
    let analysis = Search::new(65_536)
        .analyze_move(
            state,
            state.parse_uci(uci).unwrap(),
            Limits {
                nodes: 2_000_000,
                depth: Some(depth),
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!(analysis.completed_depth, depth, "{analysis:?}");
    analysis.score
}

fn search_nodes(state: &ChessState, nodes: &[MoveNode], depth: u8) {
    for node in nodes {
        let mut after = state.clone();
        if state.side_to_move() == Side::Ivory {
            let score = analyze_move(state, &node.uci, depth);
            assert!(
                matches!(
                    score,
                    Score::Mate {
                        winner: Side::Ivory,
                        ..
                    }
                ),
                "{score:?}"
            );
        }
        after.play(after.parse_uci(&node.uci).unwrap()).unwrap();
        assert!(!matches!(
            after.status(),
            GameStatus::Draw(DrawReason::Stalemate)
        ));
        search_nodes(&after, &node.next, depth.saturating_sub(1));
    }
}

#[test]
fn queen_solutions_force_mate_without_stalemate() {
    for task in tasks("endgames.queen") {
        let state = ChessState::from_fen(&task.fen).unwrap();
        search_nodes(&state, &task.solutions, 7);
    }
    let task = &tasks("endgames.queen")[1];
    let mut trap = ChessState::from_fen(&task.fen).unwrap();
    trap.play(trap.parse_uci("g5g6").unwrap()).unwrap();
    assert_eq!(trap.status(), GameStatus::Draw(DrawReason::Stalemate));
}

#[test]
fn square_rule_catching_line_is_drawn_and_finishes_with_bare_kings() {
    let task = &tasks("endgames.square")[1];
    let mut state = ChessState::from_fen(&task.fen).unwrap();
    let mut nodes = task.solutions.as_slice();
    while let Some(node) = nodes.first() {
        if state.side_to_move() == Side::Onyx {
            assert_eq!(analyze_move(&state, &node.uci, 7), Score::Centipawns(0));
        }
        state.play(state.parse_uci(&node.uci).unwrap()).unwrap();
        nodes = &node.next;
    }
    assert_eq!(
        state.status(),
        GameStatus::Draw(DrawReason::InsufficientMaterial)
    );
    assert_eq!(state.to_position(0).pieces.len(), 2);
    let mut wrong = ChessState::from_fen(&task.fen).unwrap();
    wrong.play(wrong.parse_uci("g5h4").unwrap()).unwrap();
    assert!(forces_queen(&mut wrong, 7, &mut HashMap::new()));
}

#[test]
fn key_square_opposition_and_square_rule_geometry_match_the_boards() {
    let king_pawn = tasks("endgames.king-pawn");
    let mut key = ChessState::from_fen(&king_pawn[1].fen).unwrap();
    key.play(key.parse_uci("d5e6").unwrap()).unwrap();
    assert_eq!(
        key.piece_at(square("e6")),
        Some((Side::Ivory, PieceKind::King))
    );
    assert_eq!(
        key.piece_at(square("e5")),
        Some((Side::Ivory, PieceKind::Pawn))
    );
    let mut opposition = ChessState::from_fen(&king_pawn[2].fen).unwrap();
    opposition
        .play(opposition.parse_uci("e6d6").unwrap())
        .unwrap();
    assert_eq!(opposition.side_to_move(), Side::Onyx);
    assert_eq!(
        opposition.piece_at(square("d6")),
        Some((Side::Ivory, PieceKind::King))
    );
    assert_eq!(
        opposition.piece_at(square("d8")),
        Some((Side::Onyx, PieceKind::King))
    );
    let mut replies: Vec<_> = opposition
        .legal_moves()
        .iter()
        .map(|mv| mv.to_uci())
        .collect();
    replies.sort();
    assert_eq!(replies, ["d8c8", "d8e8"]);
    for (task, king, inside) in [
        (&tasks("endgames.square")[0], "h4", false),
        (&tasks("endgames.square")[1], "g5", true),
    ] {
        let state = ChessState::from_fen(&task.fen).unwrap();
        let pawn = square("d5");
        let king = square(king);
        assert_eq!(state.piece_at(pawn), Some((Side::Ivory, PieceKind::Pawn)));
        assert_eq!(state.piece_at(king), Some((Side::Onyx, PieceKind::King)));
        assert_eq!(
            king.file.abs_diff(pawn.file).max(7 - king.rank) <= 7 - pawn.rank,
            inside
        );
    }
}
