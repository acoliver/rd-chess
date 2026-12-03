use super::ui_plan::annotations::{
    Annotation, AnnotationDepth, AnnotationPoint, AnnotationPrimitive,
};
use super::{BoardDriver, Screen};
use crate::{
    Square,
    rules::LegalMove,
    teaching::{AnnotationPalette, Annotations},
};
use glam::{Vec2, Vec3};
use worldrunner::ui::TextRun;

impl BoardDriver {
    /// The same world-anchored primitives consumed by the native UI publisher.
    pub fn board_annotations(&self) -> Vec<Annotation> {
        if self.screen() == Screen::Play
            && let Some(annotations) = self.hint_annotations()
        {
            return annotations;
        }
        match self.screen() {
            Screen::Review => self.review_annotations(),
            Screen::Lesson | Screen::Puzzle => self.training_annotations(),
            // Text-only explanations also replace the play marks until the panel clears.
            Screen::Play => {
                if self.panel_text().is_empty() {
                    self.play_marks()
                } else {
                    self.training_annotations()
                }
            }
            _ => Vec::new(),
        }
    }
    fn training_annotations(&self) -> Vec<Annotation> {
        self.training
            .as_ref()
            .map_or_else(Vec::new, |t| t.annotations.clone())
    }
    /// Rings on the last move's squares and an outline around a king in check, derived from
    /// the game each time, so undo, restart and load recompute them with the position, and a
    /// loaded game shows the move it was saved after.
    fn play_marks(&self) -> Vec<Annotation> {
        let Some(game) = self.board.as_ref().map(super::RetainedBoard::game) else {
            return Vec::new();
        };
        let palette = palette();
        let mut marks = Vec::new();
        if let Some(mv) = game.last_move() {
            marks.push(ring(mv.from(), palette.last_move));
            marks.push(ring(mv.to(), palette.last_move));
        }
        if let Some(king) = game.checked_king() {
            marks.extend(square_outline(king, palette.check));
        }
        marks
    }
}
fn palette() -> AnnotationPalette {
    static PALETTE: std::sync::OnceLock<AnnotationPalette> = std::sync::OnceLock::new();
    *PALETTE.get_or_init(|| AnnotationPalette::bundled().expect("bundled annotation palette"))
}
/// A square outline, a different shape from the rings, so check reads without colour.
fn square_outline(square: Square, colour: [f32; 4]) -> Vec<Annotation> {
    let corner = |x: f32, y: f32| {
        AnnotationPoint::World(Vec3::new(
            f32::from(square.file) - 3.5 + x,
            f32::from(square.rank) - 3.5 + y,
            0.065,
        ))
    };
    let corners = [(-0.45, -0.45), (0.45, -0.45), (0.45, 0.45), (-0.45, 0.45)];
    (0..4)
        .map(|index| {
            let (x0, y0) = corners[index];
            let (x1, y1) = corners[(index + 1) % 4];
            annotation(AnnotationPrimitive::Line {
                from: corner(x0, y0),
                to: corner(x1, y1),
                width: 4.,
                colour,
            })
        })
        .collect()
}
pub(super) fn point(square: Square) -> AnnotationPoint {
    AnnotationPoint::World(Vec3::new(
        f32::from(square.file) - 3.5,
        f32::from(square.rank) - 3.5,
        0.065,
    ))
}
pub(super) fn square(name: &str) -> Square {
    Square::new(name.as_bytes()[0] - b'a', name.as_bytes()[1] - b'1').expect("validated annotation")
}
fn annotation(primitive: AnnotationPrimitive) -> Annotation {
    Annotation {
        primitive,
        draw_order: (-1, 0, 0),
        clip_rect: None,
        depth: AnnotationDepth::DepthTested,
    }
}
pub(super) fn ring(square: Square, colour: [f32; 4]) -> Annotation {
    annotation(AnnotationPrimitive::Circle {
        centre: point(square),
        radius: 20.,
        thickness: Some(3.),
        colour,
        segments: 64,
    })
}
pub(super) fn arrow(from: Square, to: Square, colour: [f32; 4]) -> Annotation {
    annotation(AnnotationPrimitive::Arrow {
        from: point(from),
        to: point(to),
        width: 5.,
        head_length: 17.,
        head_width: 19.,
        colour,
    })
}
pub(super) fn progressive_hint(mv: LegalMove, level: u8, colour: [f32; 4]) -> Vec<Annotation> {
    let mut annotations = Vec::new();
    if level >= 2 {
        annotations.push(ring(mv.from(), colour));
    }
    if level >= 3 {
        annotations.push(arrow(mv.from(), mv.to(), colour));
    }
    annotations
}
/// The square a world point marks, if it is one of `point`'s.
fn square_at(point: AnnotationPoint) -> Option<Square> {
    let AnnotationPoint::World(position) = point else {
        return None;
    };
    let coordinate = |value: f32| u8::try_from((value + 3.5).round() as i32).ok();
    Square::new(coordinate(position.x)?, coordinate(position.y)?).ok()
}
/// Live-status words for the labelled move arrows in `annotations`, in the order they are drawn,
/// for example "Better move arrow: d2 to d4. Threat arrow: f5 to f2". Built from the drawn list
/// so the words and the board cannot disagree. Unlabelled arrows (authored lesson arrows and
/// hints) are described by the training panel instead.
pub(super) fn labelled_arrow_description(annotations: &[Annotation]) -> String {
    annotations
        .windows(2)
        .filter_map(|pair| {
            let AnnotationPrimitive::Arrow { from, to, .. } = pair[0].primitive else {
                return None;
            };
            let AnnotationPrimitive::Label { run, .. } = &pair[1].primitive else {
                return None;
            };
            let name = if run.text == "Better" {
                "Better move".to_owned()
            } else {
                run.text.clone()
            };
            Some(format!(
                "{name} arrow: {} to {}",
                super::announcements::square_name(square_at(from)?),
                super::announcements::square_name(square_at(to)?)
            ))
        })
        .collect::<Vec<_>>()
        .join(". ")
}
pub(super) fn authored(data: &Annotations) -> Vec<Annotation> {
    let mut annotations: Vec<_> = data
        .squares
        .iter()
        .map(|name| ring(square(name), data.square_colour))
        .collect();
    annotations.extend(
        data.arrows
            .iter()
            .map(|a| arrow(square(&a.from), square(&a.to), a.colour)),
    );
    annotations
}
pub(super) fn labelled_move(
    mv: LegalMove,
    colour: [f32; 4],
    text: &str,
    font: worldrunner::ui::FontId,
) -> Vec<Annotation> {
    let mut run = TextRun::new(font);
    run.text = text.into();
    run.font_size = 14.;
    run.color = colour;
    vec![
        arrow(mv.from(), mv.to(), colour),
        annotation(AnnotationPrimitive::Label {
            anchor: point(mv.to()),
            run,
            alignment: Vec2::new(0.5, 0.),
        }),
    ]
}
impl BoardDriver {
    pub(super) fn explanation_annotations(
        &self,
        suggestion: Option<LegalMove>,
        threat: Option<LegalMove>,
    ) -> Vec<Annotation> {
        let AnnotationPalette {
            suggestion: blue,
            threat: orange,
            ..
        } = self.training.as_ref().expect("training").palette;
        let font = self.ui.as_ref().expect("configured UI").annotation_font();
        let mut annotations = Vec::new();
        if let Some(mv) = suggestion {
            annotations.extend(labelled_move(mv, blue, "Better", font));
        }
        if let Some(mv) = threat {
            annotations.extend(labelled_move(mv, orange, "Threat", font));
        }
        annotations
    }
}

#[cfg(test)]
mod tests;
