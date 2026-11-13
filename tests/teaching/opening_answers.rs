use chess3d::{
    PieceKind, Side, Square,
    rules::{ChessState, LegalMove},
    teaching::{Course, MoveNode, Step, Task, TaskRunner, TaskStatus},
};

#[derive(Clone, Copy)]
enum Objective {
    BishopRay(&'static str),
    Castle,
    PawnAdvance(&'static str),
    PawnCapture(&'static str),
    CentralKnight,
    KnightPressure(&'static str),
    BishopCapture(&'static str),
    KnightFileBlock,
}

fn square(name: &str) -> Square {
    Square::new(name.as_bytes()[0] - b'a', name.as_bytes()[1] - b'1').unwrap()
}

fn clear_diagonal(state: &ChessState, from: Square, target: Square) -> bool {
    let df = i16::from(target.file) - i16::from(from.file);
    let dr = i16::from(target.rank) - i16::from(from.rank);
    if df == 0 || df.abs() != dr.abs() {
        return false;
    }
    (1..df.abs()).all(|step| {
        let file = u8::try_from(i16::from(from.file) + step * df.signum()).unwrap();
        let rank = u8::try_from(i16::from(from.rank) + step * dr.signum()).unwrap();
        state.piece_at(Square::new(file, rank).unwrap()).is_none()
    })
}

fn meets_objective(state: &ChessState, mv: LegalMove, objective: Objective) -> bool {
    let (_, kind) = state.piece_at(mv.from()).unwrap();
    match objective {
        Objective::BishopRay(target) => {
            let mut after = state.clone();
            after.play(mv).unwrap();
            kind == PieceKind::Bishop && clear_diagonal(&after, mv.to(), square(target))
        }
        Objective::Castle => kind == PieceKind::King && mv.from().file == 4 && mv.to().file == 6,
        Objective::PawnAdvance(target) => {
            kind == PieceKind::Pawn && mv.from().file == mv.to().file && mv.to() == square(target)
        }
        Objective::PawnCapture(target) => {
            kind == PieceKind::Pawn && mv.from().file != mv.to().file && mv.to() == square(target)
        }
        Objective::CentralKnight => {
            kind == PieceKind::Knight && [square("c3"), square("f3")].contains(&mv.to())
        }
        Objective::KnightPressure(target) => {
            let target = square(target);
            let df = mv.to().file.abs_diff(target.file);
            let dr = mv.to().rank.abs_diff(target.rank);
            kind == PieceKind::Knight && [(1, 2), (2, 1)].contains(&(df, dr))
        }
        Objective::BishopCapture(target) => {
            kind == PieceKind::Bishop
                && mv.to() == square(target)
                && state.piece_at(mv.to()).is_some()
        }
        Objective::KnightFileBlock => {
            kind == PieceKind::Knight && mv.to().file == 5 && (3..=5).contains(&mv.to().rank)
        }
    }
}

struct Case {
    id: &'static str,
    setup: &'static str,
    objectives: &'static [Objective],
}

use Objective::{
    BishopCapture, BishopRay, Castle, CentralKnight, KnightFileBlock, KnightPressure, PawnAdvance,
    PawnCapture,
};

const CASES: [Case; 8] = [
    Case {
        id: "openings.italian",
        setup: "e2e4 e7e5 g1f3 b8c6",
        objectives: &[BishopRay("f7"), Castle],
    },
    Case {
        id: "openings.italian",
        setup: "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5",
        objectives: &[PawnAdvance("c3"), PawnAdvance("d4"), PawnCapture("d4")],
    },
    Case {
        id: "openings.queens-gambit",
        setup: "d2d4 d7d5",
        objectives: &[PawnAdvance("c4"), CentralKnight],
    },
    Case {
        id: "openings.queens-gambit",
        setup: "d2d4 d7d5 c2c4 d5c4",
        objectives: &[PawnAdvance("e3"), BishopCapture("c4")],
    },
    Case {
        id: "openings.pawn-breaks",
        setup: "e2e4 e7e6 d2d4 d7d5 e4e5",
        objectives: &[PawnAdvance("c5"), KnightPressure("d4")],
    },
    Case {
        id: "openings.pawn-breaks",
        setup: "e2e4 c7c6 d2d4 d7d5 e4e5 c8f5 g1f3 e7e6 f1e2",
        objectives: &[PawnAdvance("c5"), KnightPressure("d4")],
    },
    Case {
        id: "openings.queen-sortie",
        setup: "e2e4 e7e5 d1h5",
        objectives: &[KnightPressure("e5"), PawnAdvance("g6")],
    },
    Case {
        id: "openings.queen-sortie",
        setup: "e2e4 e7e5 d1h5 b8c6 f1c4 g7g6 h5f3",
        objectives: &[KnightFileBlock, BishopRay("f2")],
    },
];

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

fn checkpoint(task: &Task, prefix: &[String]) -> TaskRunner {
    let mut runner = TaskRunner::new(task.clone()).unwrap();
    for uci in prefix {
        runner.submit(uci).unwrap();
        assert_eq!(runner.status(), &TaskStatus::Correct);
    }
    runner
}

fn sorted_nodes(nodes: &[MoveNode]) -> Vec<String> {
    let mut moves: Vec<_> = nodes.iter().map(|node| node.uci.clone()).collect();
    moves.sort();
    moves
}

fn verify_checkpoint(task: &Task, prefix: &[String], nodes: &[MoveNode], objective: Objective) {
    let runner = checkpoint(task, prefix);
    let state = runner.board();
    let mut expected = Vec::new();
    let mut legal = Vec::new();
    for mv in state.legal_moves() {
        let uci = mv.to_uci();
        legal.push(uci.clone());
        let accepted = meets_objective(state, mv, objective);
        let mut probe = checkpoint(task, prefix);
        probe.submit(&uci).unwrap();
        if accepted {
            expected.push(uci.clone());
            assert!(matches!(
                probe.status(),
                TaskStatus::Correct | TaskStatus::Completed
            ));
        } else {
            assert!(matches!(probe.status(), TaskStatus::Wrong(_)), "{uci}");
            assert_eq!(probe.board(), state);
            if let Some(feedback) = task.feedback.get(&uci) {
                assert_eq!(probe.status(), &TaskStatus::Wrong(feedback.clone()));
            }
        }
    }
    expected.sort();
    legal.sort();
    assert!(!expected.is_empty());
    assert_eq!(sorted_nodes(nodes), expected, "{}", state.to_fen());
    eprintln!(
        "{} | legal {}: {} | accepted: {}",
        state.to_fen(),
        legal.len(),
        legal.join(" "),
        expected.join(" ")
    );
}

fn verify_tree(task: &Task, prefix: &[String], nodes: &[MoveNode], objectives: &[Objective]) {
    verify_checkpoint(task, prefix, nodes, objectives[0]);
    for node in nodes {
        let mut runner = checkpoint(task, prefix);
        runner.submit(&node.uci).unwrap();
        if node.next.is_empty() {
            assert_eq!(objectives.len(), 1);
            assert_eq!(runner.status(), &TaskStatus::Completed);
        } else {
            assert_eq!(node.next.len(), 1);
            let mut next = prefix.to_vec();
            next.push(node.uci.clone());
            verify_tree(task, &next, &node.next[0].next, &objectives[1..]);
        }
    }
}

#[test]
fn every_opening_checkpoint_accepts_exactly_the_moves_meeting_its_objective() {
    for pair in CASES.chunks_exact(2) {
        let tasks = tasks(pair[0].id);
        assert_eq!(tasks.len(), pair.len());
        for (case, task) in pair.iter().zip(tasks) {
            let mut state = ChessState::initial();
            for uci in case.setup.split_whitespace() {
                state.play(state.parse_uci(uci).unwrap()).unwrap();
            }
            assert_eq!(state.to_fen(), task.fen, "{}", case.id);
            assert!(!task.feedback.is_empty());
            assert!(!task.solutions[0].next.is_empty(), "needs a scripted reply");
            verify_tree(&task, &[], &task.solutions, case.objectives);
        }
    }
}

#[test]
fn italian_knight_feedback_is_accurate_before_and_after_the_pawn_exchange() {
    let task = tasks("openings.italian").remove(1);
    for (line, occupant, san) in [
        ("", None, "Nd4"),
        ("c2c3", None, "Nd4"),
        ("c2c3 d2d4", Some((Side::Onyx, PieceKind::Pawn)), "Nxd4"),
    ] {
        let prefix: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        let mut runner = checkpoint(&task, &prefix);
        let before = runner.board().clone();
        assert_eq!(before.piece_at(square("d4")), occupant);
        let knight_move = before.parse_uci("f3d4").unwrap();
        assert_eq!(before.to_san(knight_move).unwrap(), san);
        runner.submit("f3d4").unwrap();
        let TaskStatus::Wrong(feedback) = runner.status() else {
            panic!("expected knight-move feedback at {line:?}");
        };
        assert!(!feedback.contains("Nxd4"), "{feedback}");
        assert!(!feedback.contains('x'), "{feedback}");
        assert!(feedback.contains("Follow the c3-d4 pawn plan."));
        assert!(feedback.contains("After Black captures on d4, recapture with the c-pawn"));
        assert!(feedback.contains("restore the central pawn pair"));
        assert_eq!(runner.board(), &before);
    }
    let mut runner = checkpoint(&task, &["c2c3".into(), "d2d4".into()]);
    let recapture = runner.board().parse_uci("c3d4").unwrap();
    assert_eq!(runner.board().to_san(recapture).unwrap(), "cxd4");
    runner.submit("c3d4").unwrap();
    assert_eq!(runner.status(), &TaskStatus::Completed);
    for name in ["d4", "e4"] {
        assert_eq!(
            runner.board().piece_at(square(name)),
            Some((Side::Ivory, PieceKind::Pawn))
        );
    }
}

#[test]
fn opening_prerequisites_tags_and_glossary_are_validated() {
    let course = Course::bundled().unwrap();
    for id in ["italian", "queens-gambit", "pawn-breaks", "queen-sortie"] {
        let lesson = course.lesson(&format!("openings.{id}")).unwrap();
        assert_eq!(lesson.requires, ["openings.reasons"]);
        if id != "pawn-breaks" {
            assert!(lesson.motifs.contains(&chess3d::teaching::Motif::Castling));
        }
    }
}

#[test]
fn queen_sortie_threats_and_early_g_pawn_fork_are_real() {
    let mut state = ChessState::from_fen(&tasks("openings.queen-sortie")[0].fen).unwrap();
    for uci in ["g7g6", "h5e5"] {
        state.play(state.parse_uci(uci).unwrap()).unwrap();
    }
    assert!(matches!(
        state.status(),
        chess3d::rules::GameStatus::Ongoing { in_check: true, .. }
    ));
    assert!(clear_diagonal(&state, square("e5"), square("h8")));
    for task in tasks("openings.queen-sortie") {
        let mut state = ChessState::from_fen(&task.fen).unwrap();
        if state.piece_at(square("h5")) == Some((Side::Ivory, PieceKind::Queen)) {
            for uci in ["b8c6", "f1c4", "g8f6", "h5f7"] {
                state.play(state.parse_uci(uci).unwrap()).unwrap();
            }
        } else {
            for uci in ["f8c5", "f3f7"] {
                state.play(state.parse_uci(uci).unwrap()).unwrap();
            }
        }
        assert_eq!(
            state.status(),
            chess3d::rules::GameStatus::Checkmate {
                winner: Side::Ivory
            }
        );
    }
}
