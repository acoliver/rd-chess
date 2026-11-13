#![deny(clippy::too_many_lines, clippy::too_many_arguments)]
use super::GameUi;
use glam::Vec2;
use std::collections::BTreeMap;
use worldrunner::{
    simulation::{ComponentDesc, ComponentHandle, WorldError},
    ui::{HorizontalAlign, TextRun, TextSpan, VerticalAlign},
};

const HEADING: [f32; 4] = [1., 0.78, 0.35, 1.];
const MOVE: [f32; 4] = [0.45, 0.9, 1., 1.];

pub(super) type Paragraphs = BTreeMap<ComponentHandle, TextRun>;

impl GameUi {
    pub(super) fn paragraph(
        &mut self,
        handle: ComponentHandle,
        text: &str,
        moves: &[String],
        heading_end: usize,
    ) -> Result<(), WorldError> {
        let ComponentDesc::Text(mut run) = self.native.world.component(handle)?.desc.clone() else {
            unreachable!("paragraph text");
        };
        text.clone_into(&mut run.text);
        run.spans = spans(text, moves, heading_end);
        run.horizontal = HorizontalAlign::Left;
        run.vertical = VerticalAlign::Top;
        run.line_height = Some(run.font_size * 1.4);
        run.paragraph_spacing = 4.;
        let handle = self.link_paragraph(handle, &mut run, heading_end)?;
        self.native
            .world
            .set_component(handle, ComponentDesc::Text(run.clone()))?;
        self.paragraphs.insert(handle, run);
        Ok(())
    }

    pub(super) fn fit_paragraphs(&mut self, viewport: [u32; 2]) -> Result<(), WorldError> {
        let layout = self
            .native
            .world
            .ui_layout_with(viewport.into(), &self.native.router.layout)?;
        self.fit_study_background(&layout)?;
        for (&handle, source) in &self.paragraphs {
            let object = self.native.world.component(handle)?.object;
            let Some(rect) = layout.rect(object) else {
                continue;
            };
            let view = self.native.paragraph_viewport(object)?;
            let width = layout.rect(view).expect("paragraph viewport").size.x;
            let measured = self
                .native
                .fonts
                .layout(source, Vec2::new(width, rect.size.y))?;
            self.native
                .fit_scroll_paragraph(object, Vec2::new(width, measured.content_height.ceil()))?;
        }
        self.native.clamp_scrolls(viewport)
    }
}

fn spans(text: &str, moves: &[String], heading_end: usize) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    if heading_end > 0 {
        spans.push(TextSpan {
            range: 0..heading_end,
            color: HEADING,
            link: None,
        });
    }
    let mut start = heading_end;
    for token in text[heading_end..].split_inclusive(|c: char| c.is_whitespace()) {
        let word = token
            .trim()
            .trim_end_matches(['.', ',', ':', ';', '!', '?']);
        // Check/mate suffixes belong to SAN; punctuation around the token does not.
        let san = moves
            .iter()
            .find(|san| token.trim().trim_end_matches(['.', ',', ':', ';']) == san.as_str())
            .or_else(|| moves.iter().find(|san| word == san.as_str()));
        if let Some(san) = san {
            spans.push(TextSpan {
                range: start..start + san.len(),
                color: MOVE,
                link: None,
            });
        }
        start += token.len();
    }
    spans
}
