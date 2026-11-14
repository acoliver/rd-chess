#![deny(clippy::too_many_lines, clippy::too_many_arguments)]
use super::{GameUi, MenuAction, Screen};
use worldrunner::{
    simulation::{ComponentHandle, ObjectHandle, WorldError},
    ui::{UiAxis, UiControl, UiScrollView, UiSize},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::retained) struct StudyState {
    pub lessons: Vec<(String, bool)>,
    pub bands: [String; 4],
    pub tactics: Vec<String>,
    pub note: String,
    pub panel: String,
    pub emphasis: Vec<String>,
    pub controls: [bool; 5],
    pub why: bool,
}
pub(super) struct StudyWidgets {
    lessons: Vec<ObjectHandle>,
    bands: Vec<ObjectHandle>,
    tactic_list: ObjectHandle,
    tactics: Vec<ObjectHandle>,
    note: ObjectHandle,
    panel: ObjectHandle,
    viewport: ObjectHandle,
    text: ComponentHandle,
    controls: Vec<ObjectHandle>,
    commands: ObjectHandle,
    why: ObjectHandle,
}
impl GameUi {
    pub(in crate::retained) fn scroll_study_key(
        &mut self,
        key: &str,
        pressed: bool,
        viewport: [u32; 2],
    ) -> Result<bool, WorldError> {
        if !pressed {
            return Ok(false);
        }
        let direction = match key {
            "arrowup" | "up" | "pageup" => -1.,
            "arrowdown" | "down" | "pagedown" => 1.,
            _ => return Ok(false),
        };
        let view = self.study.as_ref().expect("study widgets").viewport;
        if !self.study_text_focused(view)? {
            return Ok(false);
        }
        let layout = self
            .native
            .world
            .ui_layout_with(viewport.into(), &self.native.router.layout)?;
        let Some(rect) = layout.rect(view) else {
            return Ok(false);
        };
        let scroll = self.native.router.layout.scrolls[&view];
        let step = if matches!(key, "pageup" | "pagedown") {
            rect.size.y
        } else {
            f32::from(scroll.line_step)
        };
        self.native.router.layout.scroll_to(
            &layout,
            view,
            scroll.offset() + glam::Vec2::new(0., direction * step),
        )?;
        self.dirty = true;
        Ok(true)
    }

    fn study_text_focused(&self, viewport: ObjectHandle) -> Result<bool, WorldError> {
        let mut focused = self.native.router.focused();
        while let Some(object) = focused {
            if object == viewport {
                return Ok(true);
            }
            focused = self.native.world.parent(object)?;
        }
        Ok(false)
    }

    pub(super) fn build_study(&mut self) -> Result<(), WorldError> {
        let lessons = self.lesson_browser()?;
        let (bands, tactic_list, note) = self.puzzle_browser()?;
        let panel = self.native.rect(self.native.root, [760., 180.], [0., 0.])?;
        self.native.bottom_rect(panel, [0., -24.], [0., 180.])?;
        self.native.background(panel, [760., 180.])?;
        let (viewport, text) = study_text(self, panel)?;
        let commands = self.native.rect(panel, [760., 36.], [0., -64.])?;
        self.native.stack(commands, UiAxis::Horizontal, 8);
        let actions = [
            ("Back", MenuAction::StudyBack),
            ("Next", MenuAction::StudyNext),
            ("Hint", MenuAction::StudyHint),
            ("Retry", MenuAction::StudyRetry),
            ("Exit", MenuAction::StudyExit),
        ];
        self.list_rows(commands, &actions, [144., 36.])?;
        let controls = self.rows[&commands].clone();
        let pause = self
            .pages
            .iter()
            .find(|(screen, _)| *screen == Screen::InGameMenu)
            .expect("pause page")
            .1;
        let why = self.native.text(pause, "Why?", [120., 32.], [0., -236.])?;
        self.native.control(why, UiControl::button());
        self.study = Some(StudyWidgets {
            lessons,
            bands,
            tactic_list,
            tactics: Vec::new(),
            note,
            panel,
            viewport,
            text,
            controls,
            commands,
            why,
        });
        self.native.world.set_active(panel, false)?;
        self.native.world.set_active(why, false)?;
        Ok(())
    }
    fn lesson_browser(&mut self) -> Result<Vec<ObjectHandle>, WorldError> {
        let panel = self.native.panel([680., 480.])?;
        self.pages.push((Screen::Lessons, panel));
        self.native
            .text(panel, "Lessons", [640., 40.], [0., 205.])?;
        let viewport = self.native.rect(panel, [640., 340.], [0., 0.])?;
        let list = self.native.rect(viewport, [640., 0.], [0., 0.])?;
        self.native.stack(list, UiAxis::Vertical, 4);
        self.native
            .router
            .layout
            .sizes
            .insert(list, UiSize::Content);
        self.native
            .router
            .layout
            .scrolls
            .insert(viewport, UiScrollView::new(list));
        let course = crate::teaching::Course::bundled().expect("valid bundled course");
        let entries: Vec<_> = (0..course.lessons().len())
            .map(|index| ("", MenuAction::Lesson(index)))
            .collect();
        self.list_rows(list, &entries, [640., 44.])?;
        let rows = self.rows[&list].clone();
        self.native.text(
            panel,
            "Up/Down: select  Enter: open  Escape: title",
            [640., 32.],
            [0., -210.],
        )?;
        Ok(rows)
    }
    fn puzzle_browser(
        &mut self,
    ) -> Result<(Vec<ObjectHandle>, ObjectHandle, ObjectHandle), WorldError> {
        let panel = self.native.panel([680., 560.])?;
        self.pages.push((Screen::Puzzles, panel));
        self.native.text(
            panel,
            "Puzzles: choose a tactic and a rating band",
            [640., 40.],
            [0., 255.],
        )?;
        let note = self.native.text(panel, "", [640., 28.], [0., 224.])?;
        let list = self.native.rect(panel, [640., 140.], [0., 134.])?;
        self.native.stack(list, UiAxis::Vertical, 4);
        let entries = [
            None,
            Some("under-1200"),
            Some("1200-1799"),
            Some("1800-plus"),
        ]
        .map(|band| ("", MenuAction::PuzzleBand(band)));
        self.list_rows(list, &entries, [640., 32.])?;
        let rows = self.rows[&list].clone();
        self.native.text(panel, "Tactic", [640., 26.], [0., 48.])?;
        let viewport = self.native.rect(panel, [640., 224.], [0., -78.])?;
        let tactics = self.native.rect(viewport, [640., 0.], [0., 0.])?;
        self.native.stack(tactics, UiAxis::Vertical, 4);
        self.native
            .router
            .layout
            .sizes
            .insert(tactics, UiSize::Content);
        self.native
            .router
            .layout
            .scrolls
            .insert(viewport, UiScrollView::new(tactics));
        self.native.text(
            panel,
            "Ratings describe puzzles, not your playing strength.\nEscape: title",
            [640., 52.],
            [0., -235.],
        )?;
        Ok((rows, tactics, note))
    }
    /// The tactic rows follow the theme list, which comes from the loaded pack.
    fn rebuild_tactic_rows(&mut self, labels: &[String]) -> Result<(), WorldError> {
        let widgets = self.study.as_mut().expect("study widgets");
        let list = widgets.tactic_list;
        for object in std::mem::take(&mut widgets.tactics) {
            self.native.router.controls.remove(&object);
            self.native.router.styles.remove(&object);
            self.native.world.destroy_object(object)?;
        }
        let entries: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(index, label)| (label.as_str(), MenuAction::PuzzleTactic(index)))
            .collect();
        self.list_rows(list, &entries, [640., 28.])?;
        let rows = self.rows[&list].clone();
        self.study.as_mut().expect("study widgets").tactics = rows;
        Ok(())
    }
    pub(in crate::retained) fn synchronize_study(
        &mut self,
        state: Option<StudyState>,
        screen: Screen,
    ) -> Result<(), WorldError> {
        if self.study_state.as_ref() == Some(&(state.clone(), screen)) {
            return Ok(());
        }
        if let Some(state) = &state {
            self.synchronize_why(state.why, screen)?;
            self.synchronize_study_paragraph(state, screen)?;
            self.synchronize_tactics(state)?;
        }
        let widgets = self.study.as_ref().expect("study widgets");
        if let Some(state) = &state {
            for (&object, (label, enabled)) in widgets.lessons.iter().zip(&state.lessons) {
                self.native
                    .set_text(self.native.text_handle(object), label)?;
                self.native
                    .router
                    .controls
                    .get_mut(&object)
                    .expect("row")
                    .enabled = *enabled;
            }
            for (&object, label) in widgets.bands.iter().zip(&state.bands) {
                self.native
                    .set_text(self.native.text_handle(object), label)?;
            }
            for (&object, enabled) in widgets.controls.iter().zip(state.controls) {
                self.native
                    .router
                    .controls
                    .get_mut(&object)
                    .expect("button")
                    .enabled = enabled;
            }
            self.native.set_text(
                self.native.text_handle(widgets.controls[1]),
                if state.controls[1] {
                    "Next"
                } else {
                    "Next [off]"
                },
            )?;
            let active = matches!(screen, Screen::Lesson | Screen::Puzzle);
            self.native.world.set_active(
                widgets.panel,
                active
                    || (!state.panel.is_empty()
                        && matches!(screen, Screen::Play | Screen::GameOver)),
            )?;
            self.native.world.set_active(widgets.commands, active)?;
        }
        self.study_state = Some((state, screen));
        self.dirty = true;
        Ok(())
    }
    /// The tactic rows, rebuilt when the pack's theme list changes length, and the line naming
    /// what the tactic and band choice covers.
    fn synchronize_tactics(&mut self, state: &StudyState) -> Result<(), WorldError> {
        if self.study.as_ref().expect("study widgets").tactics.len() != state.tactics.len() {
            self.rebuild_tactic_rows(&state.tactics)?;
        }
        let widgets = self.study.as_ref().expect("study widgets");
        for (&object, label) in widgets.tactics.iter().zip(&state.tactics) {
            self.native
                .set_text(self.native.text_handle(object), label)?;
        }
        self.native
            .set_text(self.native.text_handle(widgets.note), &state.note)
    }
    fn synchronize_study_paragraph(
        &mut self,
        state: &StudyState,
        screen: Screen,
    ) -> Result<(), WorldError> {
        let heading_end = if matches!(screen, Screen::Lesson | Screen::Puzzle) {
            state.panel.find('\n').unwrap_or(state.panel.len())
        } else {
            0
        };
        let widgets = self.study.as_ref().expect("study widgets");
        if self
            .study_state
            .as_ref()
            .is_none_or(|(previous, previous_screen)| {
                *previous_screen != screen
                    || previous
                        .as_ref()
                        .is_none_or(|previous| previous.panel != state.panel)
            })
        {
            let scroll = self
                .native
                .router
                .layout
                .scrolls
                .get_mut(&widgets.viewport)
                .expect("study viewport");
            *scroll = UiScrollView::new(scroll.content);
        }
        self.paragraph(widgets.text, &state.panel, &state.emphasis, heading_end)
    }
    pub(super) fn fit_study_background(
        &mut self,
        layout: &worldrunner::ui::UiLayout,
    ) -> Result<(), WorldError> {
        let panel = self.study.as_ref().expect("study widgets").panel;
        if let Some(rect) = layout.rect(panel) {
            self.native.resize_background(rect)?;
        }
        Ok(())
    }
    fn synchronize_why(&mut self, available: bool, screen: Screen) -> Result<(), WorldError> {
        let why = self.study.as_ref().expect("study widgets").why;
        let active = available && matches!(screen, Screen::InGameMenu | Screen::GameOver);
        if active {
            let parent = self
                .pages
                .iter()
                .find(|(page, _)| *page == screen)
                .expect("menu page")
                .1;
            self.native.world.set_parent(
                why,
                Some(parent),
                worldrunner::simulation::ParentSpace::KeepLocal,
            )?;
        }
        self.native.world.set_active(why, active)?;
        Ok(())
    }
    pub(super) fn study_action(&self, action: worldrunner::ui::UiAction) -> Option<MenuAction> {
        match action {
            worldrunner::ui::UiAction::Activated { object }
                if self.study.as_ref().is_some_and(|w| w.why == object) =>
            {
                Some(MenuAction::Why)
            }
            _ => None,
        }
    }
}

fn study_text(
    ui: &mut GameUi,
    panel: ObjectHandle,
) -> Result<(ObjectHandle, ComponentHandle), WorldError> {
    use worldrunner::{
        simulation::ComponentDesc,
        ui::{RectTransform, UiSemantics},
    };
    let content = ui.paragraph_scroll(panel, [728., 124.], [0., 22.])?;
    let viewport = ui.native.world.parent(content)?.expect("scroll viewport");
    let native = &mut ui.native;
    native.world.set_component(
        native.rect_handle(viewport),
        ComponentDesc::RectTransform(RectTransform {
            anchor_min: glam::Vec2::new(0., 0.5),
            anchor_max: glam::Vec2::new(1., 0.5),
            size_delta: glam::Vec2::new(-32., 124.),
            anchored_position: glam::Vec2::new(0., 22.),
            ..RectTransform::default()
        }),
    )?;
    native.router.controls.insert(viewport, UiControl::button());
    native.router.semantics.insert(
        viewport,
        UiSemantics::label("Study text: scroll with Up/Down or PageUp/PageDown"),
    );
    let object = native.text(content, "", [728., 0.], [0., 0.])?;
    let text = native.text_handle(object);
    native.left_text(text, 16.)?;
    Ok((viewport, text))
}
