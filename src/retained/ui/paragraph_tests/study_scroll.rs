use super::*;
use crate::{
    CameraPreset,
    retained::{BoardDriver, RetainedBoard, viewer_options},
    rules::ChessState,
};
use worldrunner::{
    scene::viewer::{KeyCode, LogicalKey, RetainedInput},
    simulation::{PointerButton, PointerWheel},
    ui::{UiKey, UiLinkId},
};

fn assert_viewport_over_background(ui: &GameUi) {
    let plan = ui.plan.as_ref().unwrap();
    let corners = plan.graphics[0].graphic.quads[0].corners;
    let min = corners
        .into_iter()
        .map(|p| Vec2::new(p[0], p[1]))
        .fold(Vec2::INFINITY, Vec2::min);
    let max = corners
        .into_iter()
        .map(|p| Vec2::new(p[0], p[1]))
        .fold(Vec2::NEG_INFINITY, Vec2::max);
    let view = plan.layout.rect(scroll_view(ui)).unwrap();
    for corner in view.screen_corners.unwrap() {
        assert!((min.x..=max.x).contains(&corner.x));
        assert!((min.y..=max.y).contains(&corner.y));
    }
}

fn focus_next(ui: &mut GameUi, size: [u32; 2]) {
    let (list, actions) = ui
        .bindings
        .iter()
        .find(|(_, actions)| actions.contains(&MenuAction::StudyNext))
        .unwrap();
    let index = actions
        .iter()
        .position(|action| *action == MenuAction::StudyNext)
        .unwrap();
    let object = ui.rows[list][index];
    ui.accessibility(
        worldrunner::ui::UiAccessRequest {
            target: worldrunner::ui::UiNodeId::Object(object),
            action: worldrunner::ui::UiAccessAction::Focus,
        },
        size,
    )
    .unwrap();
    assert_eq!(ui.native.router.focused(), Some(object));
}

fn long_text() -> String {
    let mut body = "Consider the position before choosing a move. ".repeat(40);
    body.truncate(1_500 - "\nLast line: fork.".len());
    body.push_str("\nLast line: fork.");
    assert_eq!(body.len(), 1_500);
    format!("Lesson heading\n{body}")
}

fn study_ui(size: [u32; 2], screen: Screen) -> GameUi {
    let mut ui = GameUi::new().unwrap();
    ui.set_course_links(&crate::teaching::Course::bundled().unwrap());
    let study = StudyState {
        lessons: Vec::new(),
        bands: std::array::from_fn(|_| String::new()),
        tactics: Vec::new(),
        note: String::new(),
        panel: long_text(),
        emphasis: Vec::new(),
        controls: [false, true, false, true, true],
        why: screen == Screen::Play,
    };
    ui.synchronize_study(Some(study), screen).unwrap();
    ui.synchronize(state(screen, ReviewUiState::default()), size)
        .unwrap();
    ui.overlay("", size).unwrap();
    ui
}

fn scroll_view(ui: &GameUi) -> ObjectHandle {
    let (object, _) = run_containing(ui, "Lesson heading");
    let content = ui.native.world.parent(object).unwrap().unwrap();
    *ui.native
        .router
        .layout
        .scrolls
        .iter()
        .find(|(_, scroll)| scroll.content == content)
        .expect("study text must use the engine scroll viewport")
        .0
}

fn center(ui: &GameUi, object: ObjectHandle, size: [u32; 2]) -> [f64; 2] {
    let corners = ui
        .plan
        .as_ref()
        .unwrap()
        .layout
        .rect(object)
        .unwrap()
        .screen_corners
        .unwrap();
    [
        f64::from(corners[0].x.midpoint(corners[2].x)),
        f64::from(size[1]) - f64::from(corners[0].y.midpoint(corners[2].y)),
    ]
}

fn wheel(ui: &mut GameUi, size: [u32; 2], lines: f64) {
    let view = scroll_view(ui);
    let point = center(ui, view, size);
    ui.pointer(PointerEvent::Moved(point), size).unwrap();
    assert!(
        ui.pointer(PointerEvent::Wheel(PointerWheel::Lines([0., lines])), size)
            .unwrap()
            .consumed
    );
    ui.overlay("", size).unwrap();
}

fn assert_last_line_visible(ui: &GameUi) {
    let (object, run) = run_containing(ui, "Lesson heading");
    assert_eq!(run.text, long_text());
    assert_bounded(ui, object, &run);
    assert_viewport_over_background(ui);
    let contribution = ui
        .plan
        .as_ref()
        .unwrap()
        .texts
        .iter()
        .find(|t| t.object == object)
        .unwrap();
    let [_, y, _, height] = contribution.clip_rect.map(f64::from);
    let glyph = contribution.quads.last().unwrap();
    assert!(f64::from(glyph.corners[0][1]) >= y);
    assert!(f64::from(glyph.corners[2][1]) <= y + height);
}

fn driver(size: [u32; 2]) -> BoardDriver {
    let board = RetainedBoard::new(ChessState::initial(), 42).unwrap();
    let options = viewer_options(board.scene(), CameraPreset::Overhead, size);
    let mut driver = BoardDriver::with_board(board);
    driver.configure(&options).unwrap();
    driver.training_action(MenuAction::Lesson(0)).unwrap();
    driver.training.as_mut().unwrap().panel = long_text();
    driver.sync_menu_ui().unwrap();
    driver.ui.as_mut().unwrap().overlay("", size).unwrap();
    driver
}

fn key_event(driver: &mut BoardDriver, name: &str, pressed: bool) {
    driver
        .handle_input(
            &RetainedInput::Key {
                key: name.into(),
                logical: LogicalKey::Character(name.into()),
                physical: KeyCode::Enter.into(),
                pressed,
                repeat: false,
            },
            None,
            None,
        )
        .unwrap();
}

fn key(driver: &mut BoardDriver, name: &str) {
    for pressed in [true, false] {
        key_event(driver, name, pressed);
    }
}

fn click(ui: &mut GameUi, point: [f64; 2], size: [u32; 2]) -> Vec<MenuAction> {
    ui.pointer(PointerEvent::Moved(point), size).unwrap();
    let mut actions = Vec::new();
    for pressed in [true, false] {
        let response = ui
            .pointer(
                PointerEvent::Button {
                    button: PointerButton::Left,
                    pressed,
                },
                size,
            )
            .unwrap();
        actions.extend(
            response
                .actions
                .into_iter()
                .filter_map(|action| ui.action(action)),
        );
    }
    actions
}

/// The action the "fork" link opens: the bundled course's fork lesson, by id, so adding a
/// lesson earlier in the course does not change the expectation.
fn fork_lesson() -> MenuAction {
    let course = crate::teaching::Course::bundled().unwrap();
    let index = course
        .lessons()
        .iter()
        .position(|lesson| lesson.id == "tactics.fork")
        .unwrap();
    MenuAction::LinkedLesson(index)
}

fn lower_link(ui: &GameUi) -> (ObjectHandle, UiLinkId) {
    let (object, run) = run_containing(ui, "Lesson heading");
    let id = run
        .spans
        .iter()
        .find_map(|span| {
            (&run.text[span.range.clone()] == "fork")
                .then_some(span.link)
                .flatten()
        })
        .expect("lower reference retained as a link");
    (object, id)
}

fn link_point(ui: &GameUi, size: [u32; 2]) -> [f64; 2] {
    let (object, id) = lower_link(ui);
    let contribution = ui
        .plan
        .as_ref()
        .unwrap()
        .texts
        .iter()
        .find(|t| t.object == object)
        .unwrap();
    let glyph = contribution
        .quads
        .iter()
        .find(|q| q.link == Some(id))
        .unwrap();
    let point = [
        f64::from(glyph.corners[0][0].midpoint(glyph.corners[2][0])),
        f64::from(glyph.corners[0][1].midpoint(glyph.corners[2][1])),
    ];
    let [x, y, w, h] = contribution.clip_rect.map(f64::from);
    assert!((x..=x + w).contains(&point[0]) && (y..=y + h).contains(&point[1]));
    [point[0], f64::from(size[1]) - point[1]]
}

#[test]
fn lesson_and_why_full_text_scrolls_to_last_line_with_wheel() {
    for size in [[800, 600], [1200, 900]] {
        for screen in [Screen::Lesson, Screen::Play] {
            let mut ui = study_ui(size, screen);
            let (_, run) = run_containing(&ui, "Lesson heading");
            assert_eq!(run.text, long_text(), "full measured source must survive");
            let view = scroll_view(&ui);
            assert!(
                ui.plan.as_ref().unwrap().layout.rect(view).unwrap().size.y
                    < ui.native
                        .fonts
                        .layout(
                            &run,
                            ui.plan
                                .as_ref()
                                .unwrap()
                                .layout
                                .rect(run_containing(&ui, "Lesson heading").0)
                                .unwrap()
                                .size
                        )
                        .unwrap()
                        .content_height
            );
            wheel(&mut ui, size, -10_000.);
            assert!(ui.native.router.layout.scrolls[&view].offset().y > 0.);
            assert_last_line_visible(&ui);
        }
    }
}

#[test]
fn focused_study_scrolls_with_arrows_and_page_keys_not_board_navigation() {
    for size in [[800, 600], [1200, 900]] {
        let mut driver = driver(size);
        let view = scroll_view(driver.ui.as_ref().unwrap());
        focus_next(driver.ui.as_mut().unwrap(), size);
        key(&mut driver, "pagedown");
        assert_eq!(
            driver.ui.as_ref().unwrap().native.router.layout.scrolls[&view].offset(),
            Vec2::ZERO
        );
        let ui = driver.ui.as_mut().unwrap();
        let point = center(ui, view, size);
        assert!(click(ui, point, size).is_empty());
        assert_eq!(ui.native.router.focused(), Some(view));
        for (name, direction) in [
            ("arrowdown", 1.),
            ("arrowup", -1.),
            ("pagedown", 1.),
            ("pageup", -1.),
        ] {
            let before = driver.ui.as_ref().unwrap().native.router.layout.scrolls[&view]
                .offset()
                .y;
            key(&mut driver, name);
            let ui = driver.ui.as_ref().unwrap();
            let after = ui.native.router.layout.scrolls[&view].offset().y;
            assert!(
                (after - before) * direction > 0.,
                "{name} must scroll in the expected direction"
            );
            assert_eq!(ui.native.router.focused(), Some(view));
            assert!(ui.focused_square().is_none());
        }
    }
}

#[test]
fn next_resets_scroll_while_unchanged_study_keeps_offset() {
    for size in [[800, 600], [1200, 900]] {
        let mut driver = driver(size);
        let ui = driver.ui.as_mut().unwrap();
        let view = scroll_view(ui);
        wheel(ui, size, -10_000.);
        let before = ui.native.router.layout.scrolls[&view].offset();
        assert!(before.y > 0.);
        driver.sync_menu_ui().unwrap();
        assert_eq!(
            driver.ui.as_ref().unwrap().native.router.layout.scrolls[&view].offset(),
            before
        );
        driver.training_action(MenuAction::StudyNext).unwrap();
        let ui = driver.ui.as_mut().unwrap();
        ui.overlay("", size).unwrap();
        assert_eq!(ui.native.router.layout.scrolls[&view].offset(), Vec2::ZERO);
        assert!(
            !run_containing(ui, "Pawns, knights and kings")
                .1
                .text
                .contains("Last line: fork.")
        );
    }
}

fn focused_action(ui: &GameUi) -> Option<ObjectHandle> {
    let (list, _) = ui
        .bindings
        .iter()
        .find(|(_, actions)| actions.contains(&MenuAction::StudyNext))
        .unwrap();
    ui.native
        .router
        .focused()
        .filter(|object| ui.rows[list].contains(object))
}

fn assert_navigation_after_study_release(name: &str) {
    for size in [[800, 600], [1200, 900]] {
        let mut driver = driver(size);
        focus_next(driver.ui.as_mut().unwrap(), size);
        if matches!(name, "arrowup" | "up") {
            key(&mut driver, "arrowdown");
        }
        let start_action = focused_action(driver.ui.as_ref().unwrap()).unwrap();
        key_event(&mut driver, name, true);
        let after = focused_action(driver.ui.as_ref().unwrap()).unwrap();
        assert_ne!(after, start_action, "initial {name} press must navigate");
        let ui = driver.ui.as_ref().unwrap();
        let view = scroll_view(ui);
        let point = center(ui, view, size);
        for input in [
            RetainedInput::PointerMoved(point),
            RetainedInput::Button {
                button: worldrunner::scene::viewer::MouseButton::Left,
                pressed: true,
            },
            RetainedInput::Button {
                button: worldrunner::scene::viewer::MouseButton::Left,
                pressed: false,
            },
        ] {
            driver.handle_input(&input, None, None).unwrap();
        }
        assert_eq!(
            driver.ui.as_ref().unwrap().native.router.focused(),
            Some(view)
        );
        key_event(&mut driver, name, false);
        for _ in 0..12 {
            key(&mut driver, "tab");
            if focused_action(driver.ui.as_ref().unwrap()) == Some(start_action) {
                break;
            }
        }
        let before = focused_action(driver.ui.as_ref().unwrap()).unwrap();
        assert_eq!(before, start_action);
        key_event(&mut driver, name, true);
        let after = focused_action(driver.ui.as_ref().unwrap()).unwrap();
        assert_ne!(
            after, before,
            "first {name} press after release must navigate"
        );
        key_event(&mut driver, name, false);
    }
}

#[test]
fn down_release_in_study_preserves_first_action_navigation() {
    for name in ["arrowdown", "down"] {
        assert_navigation_after_study_release(name);
    }
}

#[test]
fn up_release_in_study_preserves_first_action_navigation() {
    for name in ["arrowup", "up"] {
        assert_navigation_after_study_release(name);
    }
}

#[test]
fn study_scroll_does_not_intercept_any_key_release() {
    let size = [800, 600];
    let mut ui = study_ui(size, Screen::Lesson);
    let view = scroll_view(&ui);
    let point = center(&ui, view, size);
    assert!(click(&mut ui, point, size).is_empty());
    assert_eq!(ui.native.router.focused(), Some(view));
    for name in ["arrowdown", "down", "arrowup", "up", "pagedown", "pageup"] {
        let before = ui.native.router.layout.scrolls[&view].offset();
        assert!(!ui.scroll_study_key(name, false, size).unwrap(), "{name}");
        assert_eq!(ui.native.router.layout.scrolls[&view].offset(), before);
    }
}

#[test]
fn resized_study_clamps_offset_to_new_measured_content_bounds() {
    for start in [[800, 600], [1200, 900]] {
        let mut ui = study_ui(start, Screen::Lesson);
        let view = scroll_view(&ui);
        wheel(&mut ui, start, -10_000.);
        for size in [[1200, 900], [800, 600], [1200, 900]] {
            ui.overlay("", size).unwrap();
            let scroll = ui.native.router.layout.scrolls[&view];
            let layout = &ui.plan.as_ref().unwrap().layout;
            let max = (layout.rect(scroll.content).unwrap().size - layout.rect(view).unwrap().size)
                .max(Vec2::ZERO);
            assert!(scroll.offset().cmpge(Vec2::ZERO).all());
            assert!(
                scroll.offset().cmple(max).all(),
                "offset must clamp after reflow"
            );
            wheel(&mut ui, size, -10_000.);
            assert_last_line_visible(&ui);
        }
    }
}

#[test]
fn lower_study_link_is_revealed_by_tab_and_activated_with_enter_or_space() {
    for size in [[800, 600], [1200, 900]] {
        for activate in [UiKey::Enter, UiKey::Space] {
            let mut ui = study_ui(size, Screen::Lesson);
            let (object, id) = lower_link(&ui);
            for _ in 0..12 {
                if ui.native.router.focused_link() == Some((object, id)) {
                    break;
                }
                for pressed in [true, false] {
                    ui.key(UiKey::Tab, pressed, false, size).unwrap();
                }
            }
            assert_eq!(ui.native.router.focused_link(), Some((object, id)));
            ui.overlay("", size).unwrap();
            link_point(&ui, size);
            let response = ui.key(activate, true, false, size).unwrap();
            assert_eq!(
                response
                    .actions
                    .into_iter()
                    .filter_map(|action| ui.action(action))
                    .collect::<Vec<_>>(),
                [fork_lesson()]
            );
        }
    }
}

#[test]
fn lower_study_link_pointer_hit_tracks_the_scrolled_glyphs() {
    for size in [[800, 600], [1200, 900]] {
        let mut ui = study_ui(size, Screen::Lesson);
        lower_link(&ui);
        wheel(&mut ui, size, -10_000.);
        let point = link_point(&ui, size);
        assert_eq!(click(&mut ui, point, size), [fork_lesson()]);
    }
}
