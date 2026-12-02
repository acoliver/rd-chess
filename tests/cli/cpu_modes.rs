#[test]
fn pgn_check_round_trips_a_black_to_move_setup_game() {
    let initial_fen = "rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq - 0 17";
    let expected_final_fen = "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 19";
    let mut game = chess3d::rules::pgn::PgnGame::new(
        &chess3d::rules::ChessState::from_fen(initial_fen).unwrap(),
    );
    for uci in ["e7e5", "g2g4", "d8h4"] {
        let chess_move = game.state().parse_uci(uci).unwrap();
        game.play(chess_move).unwrap();
    }
    game.result = chess3d::rules::pgn::PgnResult::BlackWin;

    let pgn = game.export().unwrap();
    assert!(pgn.contains("[SetUp \"1\"]"), "{pgn}");
    assert!(pgn.contains(&format!("[FEN \"{initial_fen}\"]")), "{pgn}");
    assert!(pgn.contains("17... e5 18. g4 Qh4# 0-1"), "{pgn}");

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("black-win.pgn");
    std::fs::write(&path, pgn.as_bytes()).unwrap();
    let output = cli().arg("--pgn-check").arg(&path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("Game 1: {expected_final_fen} 0-1\n")
    );
}

#[test]
fn pgn_check_handles_escape_lines_and_preserves_raw_input_failures() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("games.pgn");
    std::fs::write(
        &path,
        "\u{feff}% initial\r\n[Event \"one\"]\n[Result \"*\"]\n1.e4\n% move\ne5 *\n% eof",
    )
    .unwrap();
    let output = cli().arg("--pgn-check").arg(&path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap().lines().count(), 1);

    std::fs::write(&path, b"% ignored but still UTF-8: \xff\n1.e4 *").unwrap();
    let output = cli().arg("--pgn-check").arg(&path).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());

    std::fs::write(&path, format!("*{}", " ".repeat(4 * 1024 * 1024 - 1))).unwrap();
    let output = cli().arg("--pgn-check").arg(&path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap().lines().count(), 1);

    std::fs::write(&path, format!("*{}", " ".repeat(4 * 1024 * 1024))).unwrap();
    let output = cli().arg("--pgn-check").arg(&path).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("<input>"));
}

use super::{assert_failure, cli};

#[test]
fn cpu_inspections_reject_every_cross_mode_pair() {
    let modes = [
        vec!["--review-moves", ""],
        vec!["--explain", "bad-fen", "e2e4"],
        vec!["--lesson", "tactics.fork"],
        vec!["--puzzle", "00008"],
        vec!["--pgn-check", "unused.pgn"],
        vec!["--review-pgn", "unused.pgn"],
        vec!["--inspect-title"],
    ];
    for (i, first) in modes.iter().enumerate() {
        for (j, second) in modes.iter().enumerate() {
            if i != j {
                let output = cli().args(first).args(second).output().unwrap();
                assert_failure(&output, "cannot be combined");
            }
        }
    }
    assert_failure(
        &cli().args(&modes[1]).args(&modes[1]).output().unwrap(),
        "--explain cannot be combined",
    );
    for mode in [&modes[0], &modes[2], &modes[3]] {
        for option in [
            vec!["--width", "1280"],
            vec!["--height", "960"],
            vec!["--view", "hero"],
        ] {
            let output = cli().args(mode).args(option).output().unwrap();
            assert!(!output.status.success(), "{output:?}");
        }
    }
    for mode in [&modes[1], &modes[2], &modes[3]] {
        let output = cli()
            .args(mode)
            .args(["--review-fen", "bad"])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{output:?}");
    }
}

#[test]
fn cpu_modes_reject_other_options_in_either_order_without_side_effects() {
    let directory = tempfile::tempdir().unwrap();
    let pgn = directory.path().join("games.pgn");
    let output = directory.path().join("unused");
    std::fs::write(&pgn, "1.e4 *").unwrap();
    for (mode, value) in [
        ("--pgn-check", pgn.to_str().unwrap()),
        ("--review-moves", ""),
    ] {
        for flags in [
            vec!["--data-dir", output.to_str().unwrap()],
            vec!["--save", output.to_str().unwrap()],
            vec!["--load", output.to_str().unwrap()],
            vec!["--capture", output.to_str().unwrap()],
            vec!["--window"],
            vec!["--view", "hero"],
            vec!["--width", "1280"],
            vec!["--height", "960"],
            vec!["--seed", "342"],
            vec!["--moves", ""],
            vec!["--play", "white", "--level", "1"],
            vec!["--level", "1"],
        ] {
            for mode_first in [true, false] {
                let mut command = cli();
                if mode_first {
                    command.args([mode, value]).args(&flags);
                } else {
                    command.args(&flags).args([mode, value]);
                }
                let result = command.output().unwrap();
                assert_failure(&result, &format!("{mode} cannot be combined"));
                assert!(result.stdout.is_empty());
                assert!(!output.exists());
                assert_eq!(std::fs::read_to_string(&pgn).unwrap(), "1.e4 *");
            }
        }
    }
}

#[test]
fn pgn_and_review_modes_are_mutually_exclusive_in_either_order() {
    for review in [vec!["--review-moves", ""], vec!["--review-fen", "bad"]] {
        for pgn_first in [true, false] {
            let mut command = cli();
            if pgn_first {
                command.args(["--pgn-check", "unused.pgn"]).args(&review);
            } else {
                command.args(&review).args(["--pgn-check", "unused.pgn"]);
            }
            let output = command.output().unwrap();
            assert_failure(&output, "--pgn-check cannot be combined");
            assert!(output.stdout.is_empty());
        }
    }
    let output = cli()
        .args([
            "--review-fen",
            chess3d::rules::INITIAL_FEN,
            "--review-moves",
            "",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("0/0"));
    let output = cli().arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    for flag in [
        "--pgn-check",
        "--review-pgn",
        "--review-game",
        "--review-side",
        "--review-moves",
        "--review-fen",
        "--data-dir",
    ] {
        assert!(help.contains(flag), "missing {flag}: {help}");
    }
}

#[cfg(not(debug_assertions))]
#[test]
#[ignore = "production budget: run cargo test --release --test cli review_moves_is_cpu_only -- --ignored"]
fn review_moves_is_cpu_only_and_reports_the_refutation() {
    let output = cli()
        .args([
            "--review-moves",
            "d1d4",
            "--review-fen",
            "4k3/8/8/8/r7/8/8/3QK3 w - - 0 1",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "240000",
        "Qd4",
        "blunder",
        "Rxd4",
        "Teachable moments",
        "ply 1",
    ] {
        assert!(text.contains(expected), "missing {expected}: {text}");
    }
}

#[test]
fn review_arguments_and_records_fail_before_writing() {
    for (args, message) in [
        (
            vec!["--review-fen", "bad"],
            "--review-fen requires --review-moves",
        ),
        (
            vec!["--review-moves", "e2e5"],
            "invalid review UCI move 'e2e5'",
        ),
        (vec!["--review-moves", "", "--review-fen", "bad"], "FEN"),
        (
            vec!["--review-moves", "", "--window"],
            "--review-moves cannot be combined",
        ),
        (
            vec!["--review-moves", "", "--moves", ""],
            "--review-moves cannot be combined",
        ),
        (vec!["--review", "unused.pgn"], "unknown argument --review"),
    ] {
        assert_failure(&cli().args(args).output().unwrap(), message);
    }
    let directory = tempfile::tempdir().unwrap();
    let save = directory.path().join("review.json");
    let output = cli()
        .args(["--review-moves", "e2e4", "--save"])
        .arg(&save)
        .output()
        .unwrap();
    assert_failure(&output, "--review-moves cannot be combined");
    assert!(!save.exists());
    let output = cli().args(["--review-moves", ""]).output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("0/0"));
}
#[test]
fn review_pgn_errors_and_option_dependencies_are_checked_without_output() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("bad.pgn");
    std::fs::write(&path, "1. e4 e4 *").unwrap();
    let output = cli().arg("--review-pgn").arg(&path).output().unwrap();
    assert_failure(&output, "game 1, ply 2");
    assert_failure(&output, "token");
    assert!(output.stdout.is_empty());

    for (args, message) in [
        (
            vec!["--review-game", "2"],
            "--review-game requires --review-pgn",
        ),
        (
            vec!["--review-side", "white"],
            "--review-side requires --review-pgn",
        ),
        (
            vec!["--review-pgn", "missing.pgn", "--review-game", "0"],
            "at least 1",
        ),
        (
            vec!["--review-pgn", "missing.pgn", "--review-side", "green"],
            "must be white or black",
        ),
        (
            vec!["--review-pgn", "missing.pgn", "--window"],
            "--review-pgn cannot be combined",
        ),
        (
            vec![
                "--review-pgn",
                "missing.pgn",
                "--lesson",
                "rules.first-moves",
            ],
            "--review-pgn cannot be combined",
        ),
    ] {
        let output = cli().args(args).output().unwrap();
        assert_failure(&output, message);
        assert!(output.stdout.is_empty());
    }
}

#[cfg(not(debug_assertions))]
#[test]
#[ignore = "production budget: run cargo test --release --test cli review_pgn_selects_second_game_and_reports_hanging_queen -- --ignored"]
fn review_pgn_selects_second_game_and_reports_hanging_queen() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("games.pgn");
    std::fs::write(
        &path,
        "1. e4 e5 *\n[SetUp \"1\"]\n[FEN \"4k3/8/8/8/r7/8/8/3QK3 w - - 0 1\"]\n[Result \"*\"]\n1. Qd4 Rxd4 *\n",
    )
    .unwrap();
    let output = cli()
        .arg("--review-pgn")
        .arg(&path)
        .args(["--review-game", "2", "--review-side", "white"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("1 | Qd4 |"), "{text}");
    assert!(text.contains(" | blunder |"), "{text}");
    assert!(text.contains("ply 1: Qd4 (blunder"), "{text}");
}

#[test]
fn pgn_mode_excludes_every_teaching_mode_in_either_order() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("games.pgn");
    std::fs::write(&path, "1.e4 *").unwrap();
    let fen = "7k/8/5KQ1/8/8/8/8/8 w - - 0 1";
    for teaching in [
        vec!["--lesson", "rules.first-moves"],
        vec!["--puzzle", "00008"],
        vec!["--explain", fen, "g6g7"],
        vec!["--explain", fen, "g6g7", "--explain-verbose"],
    ] {
        for pgn_first in [true, false] {
            let mut command = cli();
            if pgn_first {
                command.arg("--pgn-check").arg(&path).args(&teaching);
            } else {
                command.args(&teaching).arg("--pgn-check").arg(&path);
            }
            let output = command.output().unwrap();
            assert_failure(&output, "--pgn-check cannot be combined");
            assert!(output.stdout.is_empty());
        }
    }
}

#[test]
fn lesson_and_puzzle_inspection_reject_even_default_valued_game_options() {
    let directory = tempfile::tempdir().unwrap();
    let data = directory.path().join("application-data");
    for mode in [["--lesson", "rules.first-moves"], ["--puzzle", "00008"]] {
        for extra in [
            vec!["--view", "hero"],
            vec!["--width", "1280"],
            vec!["--height", "960"],
            vec!["--data-dir", data.to_str().unwrap()],
        ] {
            for teaching_first in [true, false] {
                let mut command = cli();
                if teaching_first {
                    command.args(mode).args(&extra);
                } else {
                    command.args(&extra).args(mode);
                }
                let output = command.output().unwrap();
                assert_failure(&output, "teaching inspection cannot combine");
                assert!(output.stdout.is_empty());
                assert!(!data.exists());
            }
        }
    }
}
