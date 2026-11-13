use super::{forces_queen, square, tasks};
use chess3d::{
    PieceKind, Side,
    rules::{ChessState, DrawReason, GameStatus, LegalMove, PromotionPiece},
    teaching::{Goal, MoveNode, Task, TaskRunner, TaskStatus},
};
use std::collections::HashMap;

fn submit_line(task: &Task, line: &[&str]) -> TaskRunner {
    let mut runner = TaskRunner::new(task.clone()).unwrap();
    for uci in line {
        runner.submit(uci).unwrap();
        assert!(
            matches!(runner.status(), TaskStatus::Correct | TaskStatus::Completed),
            "{uci}: {:?}",
            runner.status()
        );
    }
    runner
}

fn sorted_moves(nodes: &[MoveNode]) -> Vec<String> {
    let mut moves: Vec<_> = nodes.iter().map(|node| node.uci.clone()).collect();
    moves.sort();
    moves
}

#[test]
fn equivalent_key_square_catching_and_barrier_answers_are_accepted() {
    for (id, index, line) in [
        ("endgames.king-pawn", 1, vec!["d5d6"]),
        ("endgames.king-pawn", 1, vec!["d5e6"]),
        ("endgames.square", 1, vec!["g5f5", "f5e6", "e6d7"]),
        ("endgames.square", 1, vec!["g5f6", "f6e6", "e6d7"]),
        ("endgames.square", 1, vec!["g5g6", "g6f6", "f6e7", "e7d8"]),
        ("endgames.queen", 0, vec!["e4g2"]),
        ("endgames.queen", 0, vec!["e4g4"]),
    ] {
        let runner = submit_line(&tasks(id)[index], &line);
        assert_eq!(runner.status(), &TaskStatus::Completed);
    }
}

#[test]
fn either_reachable_key_square_has_a_legal_winning_continuation() {
    let task = &tasks("endgames.king-pawn")[1];
    let state = ChessState::from_fen(&task.fen).unwrap();
    let mut key_moves: Vec<_> = state
        .legal_moves()
        .into_iter()
        .filter(|mv| {
            [square("d6"), square("e6"), square("f6")].contains(&mv.to())
                && state.piece_at(mv.from()) == Some((Side::Ivory, PieceKind::King))
        })
        .map(LegalMove::to_uci)
        .collect();
    key_moves.sort();
    assert_eq!(key_moves, ["d5d6", "d5e6"]);
    assert_eq!(sorted_moves(&task.solutions), key_moves);
    let mut memo = HashMap::new();
    let mut after = state;
    for uci in [
        "d5d6", "f8f7", "d6d7", "f7f8", "e5e6", "f8g7", "e6e7", "g7f7", "e7e8q",
    ] {
        let mv = after.parse_uci(uci).unwrap();
        let solver_turn = after.side_to_move() == Side::Ivory;
        after.play(mv).unwrap();
        if solver_turn {
            assert!(forces_queen(&mut after.clone(), 13, &mut memo));
        }
    }
    assert_eq!(
        after.piece_at(square("e8")),
        Some((Side::Ivory, PieceKind::Queen))
    );
}

fn accepted_mates(task: &Task, prefix: &[&str]) -> Vec<String> {
    let checkpoint = submit_line(task, prefix);
    let state = checkpoint.board();
    let mut mates = Vec::new();
    for mv in state.legal_moves() {
        let mut after = state.clone();
        after.play(mv).unwrap();
        if after.status()
            == (GameStatus::Checkmate {
                winner: Side::Ivory,
            })
        {
            let mut runner = submit_line(task, prefix);
            runner.submit(&mv.to_uci()).unwrap();
            assert_eq!(runner.status(), &TaskStatus::Completed, "{}", mv.to_uci());
            assert_eq!(runner.board().to_fen(), after.to_fen());
            mates.push(mv.to_uci());
        }
    }
    mates.sort();
    mates
}

#[test]
fn queen_task_accepts_every_immediate_mate_at_both_checkpoints() {
    let task = &tasks("endgames.queen")[1];
    assert_eq!(task.goal, Goal::AnyMate);
    assert_eq!(accepted_mates(task, &[]), ["g5g7"]);
    assert_eq!(accepted_mates(task, &["f6f7"]), ["g5g7", "g5h4", "g5h5"]);
}

#[test]
fn queen_task_rejects_stalemate_without_losing_the_king_support_line() {
    let task = &tasks("endgames.queen")[1];
    let mut runner = TaskRunner::new(task.clone()).unwrap();
    let before = runner.board().to_fen();
    runner.submit("g5g6").unwrap();
    assert!(matches!(runner.status(), TaskStatus::Wrong(text) if text.contains("stalemate")));
    assert_eq!(runner.board().to_fen(), before);
    runner.submit("f6f7").unwrap();
    assert_eq!(runner.status(), &TaskStatus::Correct);
    assert_eq!(runner.board().to_fen(), "8/5K1k/8/6Q1/8/8/8/8 w - - 2 2");
    assert_eq!(runner.board().side_to_move(), Side::Ivory);
    runner.submit("g5h4").unwrap();
    assert_eq!(runner.status(), &TaskStatus::Completed);
}

#[test]
fn barrier_answers_are_exactly_the_safe_quiet_g_file_moves_leaving_h7() {
    let task = &tasks("endgames.queen")[0];
    let state = ChessState::from_fen(&task.fen).unwrap();
    assert!(
        state.parse_uci("e4g6").is_err(),
        "the king on f5 blocks this diagonal"
    );
    let mut barriers = Vec::new();
    for mv in state
        .legal_moves()
        .into_iter()
        .filter(|mv| mv.from() == square("e4") && mv.to().file == 6)
    {
        let mut after = state.clone();
        after.play(mv).unwrap();
        if matches!(
            after.status(),
            GameStatus::Ongoing {
                in_check: false,
                ..
            }
        ) && after.parse_uci("h8h7").is_ok()
            && !after
                .legal_moves()
                .iter()
                .any(|reply| reply.to() == mv.to())
        {
            barriers.push(mv.to_uci());
        }
    }
    barriers.sort();
    assert_eq!(barriers, ["e4g2", "e4g4"]);
    assert_eq!(sorted_moves(&task.solutions), barriers);
}

fn prove_rejected_catches_lose(state: &ChessState, nodes: &[MoveNode]) {
    let mut memo = HashMap::new();
    for mv in state.legal_moves() {
        if nodes.iter().any(|node| node.uci == mv.to_uci()) {
            continue;
        }
        let mut after = state.clone();
        after.play(mv).unwrap();
        assert!(
            forces_queen(&mut after, 13, &mut memo),
            "{} after {} has no proved forced promotion",
            state.to_fen(),
            mv.to_uci()
        );
    }
}

fn drawing_king_moves(state: &ChessState) -> Vec<String> {
    let pawn = state
        .to_position(0)
        .pieces
        .into_iter()
        .find(|piece| piece.kind == PieceKind::Pawn)
        .map(|piece| piece.square);
    let mut moves = Vec::new();
    for mv in state.legal_moves() {
        let mut after = state.clone();
        after.play(mv).unwrap();
        let caught = after.status() == GameStatus::Draw(DrawReason::InsufficientMaterial);
        let inside = pawn.is_some_and(|pawn| {
            mv.to().file.abs_diff(pawn.file).max(7 - mv.to().rank) <= 7 - pawn.rank
        });
        if caught || inside {
            moves.push(mv.to_uci());
        }
    }
    moves.sort();
    moves
}

fn verify_drawing_choices(state: &ChessState, nodes: &[MoveNode], task: &Task, prefix: &[String]) {
    if state.side_to_move() == Side::Onyx {
        // A shallow search can score the drawn ...Kg6 nonzero before it sees the catch.
        assert_eq!(
            sorted_moves(nodes),
            drawing_king_moves(state),
            "{}",
            state.to_fen()
        );
        prove_rejected_catches_lose(state, nodes);
    }
    for node in nodes {
        let mut after = state.clone();
        after.play(after.parse_uci(&node.uci).unwrap()).unwrap();
        let mut line = prefix.to_vec();
        if state.side_to_move() == Side::Onyx {
            line.push(node.uci.clone());
        }
        if node.next.is_empty() {
            assert_eq!(
                after.status(),
                GameStatus::Draw(DrawReason::InsufficientMaterial)
            );
            let moves: Vec<_> = line.iter().map(String::as_str).collect();
            assert_eq!(submit_line(task, &moves).status(), &TaskStatus::Completed);
        } else {
            verify_drawing_choices(&after, &node.next, task, &line);
        }
    }
}

#[test]
fn catching_tree_accepts_every_drawing_king_move_at_each_solver_checkpoint() {
    let task = &tasks("endgames.square")[1];
    let state = ChessState::from_fen(&task.fen).unwrap();
    verify_drawing_choices(&state, &task.solutions, task, &[]);
}

#[test]
fn opposition_accepts_each_king_support_square_that_clears_the_pawn_file() {
    let task = &tasks("endgames.king-pawn")[2];
    let checkpoint = submit_line(task, &["e6d6", "d6e7"]);
    let state = checkpoint.board();
    let mut support: Vec<_> = state
        .legal_moves()
        .into_iter()
        .filter(|mv| {
            state.piece_at(mv.from()) == Some((Side::Ivory, PieceKind::King))
                && mv.to().file != square("e8").file
                && mv.to().file.abs_diff(square("e8").file) <= 1
                && mv.to().rank.abs_diff(square("e8").rank) <= 1
        })
        .map(LegalMove::to_uci)
        .collect();
    support.sort();
    assert_eq!(support, ["e7d7", "e7d8", "e7f7", "e7f8"]);
    let nodes = &task.solutions[0].next[0].next[0].next[0].next;
    assert_eq!(sorted_moves(nodes), support);
    for uci in support {
        let runner = submit_line(task, &["e6d6", "d6e7", &uci, "e5e6", "e6e7", "e7e8q"]);
        assert_eq!(runner.status(), &TaskStatus::Completed);
    }
}

fn advancing_pawn_moves(state: &ChessState) -> Vec<String> {
    let mut moves: Vec<_> = state
        .legal_moves()
        .into_iter()
        .filter(|mv| {
            state.piece_at(mv.from()) == Some((Side::Ivory, PieceKind::Pawn))
                && mv
                    .promotion()
                    .is_none_or(|kind| kind == PromotionPiece::Queen)
        })
        .map(LegalMove::to_uci)
        .collect();
    moves.sort();
    moves
}

fn verify_pawn_choices(state: &ChessState, nodes: &[MoveNode]) {
    if state.side_to_move() == Side::Ivory {
        assert_eq!(sorted_moves(nodes), advancing_pawn_moves(state));
    }
    for node in nodes {
        let mut after = state.clone();
        after.play(after.parse_uci(&node.uci).unwrap()).unwrap();
        if !node.next.is_empty() {
            verify_pawn_choices(&after, &node.next);
        }
    }
}

#[test]
fn pawn_race_and_trade_tasks_accept_every_objective_move() {
    for id in ["endgames.king-pawn", "endgames.square"] {
        let task = &tasks(id)[0];
        let state = ChessState::from_fen(&task.fen).unwrap();
        verify_pawn_choices(&state, &task.solutions);
    }
    for task in tasks("endgames.trade") {
        let state = ChessState::from_fen(&task.fen).unwrap();
        let mut captures: Vec<_> = state
            .legal_moves()
            .into_iter()
            .filter(|mv| {
                state
                    .piece_at(mv.to())
                    .is_some_and(|(side, _)| side == Side::Onyx)
            })
            .map(LegalMove::to_uci)
            .collect();
        captures.sort();
        assert_eq!(sorted_moves(&task.solutions), captures);
        let trade = &task.solutions[0];
        let mut after = state.clone();
        after.play(after.parse_uci(&trade.uci).unwrap()).unwrap();
        verify_pawn_choices(&after, &trade.next);
    }
}

#[test]
fn opposition_and_seventh_rank_entry_have_unique_objective_moves() {
    let task = &tasks("endgames.king-pawn")[2];
    let state = ChessState::from_fen(&task.fen).unwrap();
    let mut opposition: Vec<_> = state
        .legal_moves()
        .into_iter()
        .filter(|mv| {
            state.piece_at(mv.from()) == Some((Side::Ivory, PieceKind::King))
                && ((mv.to().file == square("d8").file && mv.to().rank == 5)
                    || (mv.to().rank == 7 && mv.to().file.abs_diff(3) == 2))
        })
        .map(LegalMove::to_uci)
        .collect();
    opposition.sort();
    assert_eq!(opposition, ["e6d6"]);
    assert_eq!(sorted_moves(&task.solutions), opposition);
    let checkpoint = submit_line(task, &["e6d6"]);
    let entry: Vec<_> = checkpoint
        .board()
        .legal_moves()
        .into_iter()
        .filter(|mv| mv.to().rank == 6)
        .map(LegalMove::to_uci)
        .collect();
    assert_eq!(entry, ["d6e7"]);
    assert_eq!(sorted_moves(&task.solutions[0].next[0].next), entry);
    for support in &task.solutions[0].next[0].next[0].next[0].next {
        let checkpoint = submit_line(task, &["e6d6", "d6e7", &support.uci]);
        verify_pawn_choices(checkpoint.board(), &support.next[0].next);
    }
}
