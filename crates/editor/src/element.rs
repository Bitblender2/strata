use std::ops::Range;

use gpui::{
    App, Bounds, ElementId, ElementInputHandler, Entity, FontStyle, GlobalElementId, Hsla, LayoutId, PaintQuad, Pixels,
    Point, ShapedLine, SharedString, Style, TextRun, Window, fill, font, point, prelude::*, px, relative, size,
};
use sql_lang::TokenKind;
use theme::ActiveTheme;

use crate::buffer;
use crate::sql_editor::{FONT_SIZE, LINE_HEIGHT, SqlEditor};

const GUTTER_PADDING: f32 = 14.;
const DIGIT_WIDTH: f32 = 7.9;
const TEXT_INSET: f32 = 10.;
const TOP_PADDING: f32 = 6.;
const BOTTOM_PADDING: f32 = 120.;

pub(crate) struct EditorLayout {
    pub text_origin: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
}

impl EditorLayout {
    pub fn shaped_line(&self, line: usize) -> Option<&ShapedLine> {
        line.checked_sub(self.first_line).and_then(|index| self.lines.get(index))
    }
}

pub(crate) struct EditorElement {
    editor: Entity<SqlEditor>,
}

impl EditorElement {
    pub fn new(editor: Entity<SqlEditor>) -> Self {
        Self { editor }
    }
}

pub(crate) struct Prepaint {
    gutter: Bounds<Pixels>,
    background_quads: Vec<PaintQuad>,
    text_origin: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
    numbers: Vec<(Point<Pixels>, ShapedLine)>,
    placeholder: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
}

fn token_color(kind: TokenKind, cx: &App) -> Hsla {
    let colors = cx.theme().colors;
    match kind {
        TokenKind::Keyword => colors.accent,
        TokenKind::String => colors.success,
        TokenKind::Number | TokenKind::Parameter => colors.warning,
        TokenKind::Comment => colors.text_faint,
        TokenKind::Operator | TokenKind::Punctuation | TokenKind::Semicolon => colors.text_muted,
        TokenKind::QuotedIdentifier => colors.text,
        TokenKind::Identifier | TokenKind::Whitespace => colors.text,
    }
}

fn runs_for_line(editor: &SqlEditor, range: Range<usize>, family: &SharedString, cx: &App) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let base = font(family.clone());
    let mut covered = range.start;
    for token in editor.tokens.iter().filter(|token| token.range.end > range.start && token.range.start < range.end) {
        let start = token.range.start.max(range.start);
        let end = token.range.end.min(range.end);
        if start > covered {
            runs.push(TextRun {
                len: start - covered,
                font: base.clone(),
                color: cx.theme().colors.text,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        let mut token_font = base.clone();
        if token.kind == TokenKind::Comment {
            token_font.style = FontStyle::Italic;
        }
        runs.push(TextRun {
            len: end - start,
            font: token_font,
            color: token_color(token.kind, cx),
            background_color: None,
            underline: None,
            strikethrough: None,
        });
        covered = end;
    }
    if covered < range.end {
        runs.push(TextRun {
            len: range.end - covered,
            font: base,
            color: cx.theme().colors.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    runs
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let line_count = self.editor.read(cx).line_starts.len();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = px(line_count as f32 * LINE_HEIGHT + TOP_PADDING + BOTTOM_PADDING).into();
        style.min_size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let colors = cx.theme().colors;
        let family = cx.theme().mono_font.clone();
        let editor = self.editor.read(cx);
        let line_count = editor.line_starts.len();
        let digits = line_count.max(10).to_string().len() as f32;
        let gutter_width = digits * DIGIT_WIDTH + GUTTER_PADDING * 2.;
        let gutter = Bounds::new(bounds.origin, size(px(gutter_width), bounds.size.height));
        let text_origin = point(bounds.origin.x + px(gutter_width + TEXT_INSET), bounds.origin.y + px(TOP_PADDING));
        let mask = window.content_mask().bounds;
        let first_line = (f32::from(mask.origin.y - text_origin.y) / LINE_HEIGHT).floor().max(0.) as usize;
        let last_line = ((f32::from(mask.origin.y + mask.size.height - text_origin.y) / LINE_HEIGHT).ceil().max(0.) as usize + 1)
            .min(line_count);
        let font_size = px(FONT_SIZE);
        let focused = editor.focus_handle.is_focused(window);
        let cursor_offset = editor.cursor();
        let cursor_line = buffer::line_of(&editor.line_starts, cursor_offset);

        let mut lines = Vec::new();
        let mut numbers = Vec::new();
        let mut background_quads = Vec::new();
        let line_top = |line: usize| text_origin.y + px(line as f32 * LINE_HEIGHT);
        let row_bounds = |line: usize| {
            Bounds::new(
                point(bounds.origin.x + px(gutter_width), line_top(line)),
                size(bounds.size.width - px(gutter_width), px(LINE_HEIGHT)),
            )
        };

        if focused && editor.selection.is_empty() && first_line <= cursor_line && cursor_line < last_line.max(first_line + 1) {
            background_quads.push(fill(row_bounds(cursor_line), colors.hover.opacity(0.6)));
        }
        if let Some(error_line) = editor.error_line.filter(|line| *line < line_count) {
            background_quads.push(fill(row_bounds(error_line), colors.danger.opacity(0.18)));
            background_quads.push(fill(
                Bounds::new(point(bounds.origin.x, line_top(error_line)), size(px(3.), px(LINE_HEIGHT))),
                colors.danger,
            ));
        }

        for line in first_line..last_line {
            let range = buffer::line_range(&editor.text, &editor.line_starts, line);
            let text: SharedString = editor.text[range.clone()].to_string().into();
            let runs = runs_for_line(editor, range.clone(), &family, cx);
            let shaped = window.text_system().shape_line(text, font_size, &runs, None);

            let selection = editor.selection.clone();
            if !selection.is_empty() && selection.start <= range.end && selection.end >= range.start {
                let start = selection.start.max(range.start) - range.start;
                let end = selection.end.min(range.end) - range.start;
                let mut right = shaped.x_for_index(end);
                if selection.end > range.end {
                    right += px(DIGIT_WIDTH * 0.6);
                }
                background_quads.push(fill(
                    Bounds::from_corners(
                        point(text_origin.x + shaped.x_for_index(start), line_top(line)),
                        point(text_origin.x + right, line_top(line) + px(LINE_HEIGHT)),
                    ),
                    colors.selection,
                ));
            }

            let number: SharedString = (line + 1).to_string().into();
            let number_color = if line == cursor_line && focused {
                colors.text_muted
            } else if Some(line) == editor.error_line {
                colors.danger
            } else {
                colors.text_faint
            };
            let number_run = TextRun {
                len: number.len(),
                font: font(family.clone()),
                color: number_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped_number = window.text_system().shape_line(number, font_size, &[number_run], None);
            let number_x = bounds.origin.x + px(gutter_width - GUTTER_PADDING) - shaped_number.width;
            numbers.push((point(number_x, line_top(line)), shaped_number));
            lines.push(shaped);
        }

        let placeholder = editor.text.is_empty().then(|| {
            let text = editor.placeholder.clone();
            let run = TextRun {
                len: text.len(),
                font: font(family.clone()),
                color: colors.text_faint,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(text, font_size, &[run], None)
        });

        let cursor = focused
            .then(|| {
                let shaped = cursor_line.checked_sub(first_line).and_then(|index| lines.get(index))?;
                let range = buffer::line_range(&editor.text, &editor.line_starts, cursor_line);
                let x = shaped.x_for_index(cursor_offset.saturating_sub(range.start).min(range.len()));
                Some(fill(
                    Bounds::new(point(text_origin.x + x, line_top(cursor_line)), size(px(2.), px(LINE_HEIGHT))),
                    colors.accent,
                ))
            })
            .flatten();

        Prepaint {
            gutter,
            background_quads,
            text_origin,
            first_line,
            lines,
            numbers,
            placeholder,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let colors = cx.theme().colors;
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, self.editor.clone()), cx);
        window.paint_quad(fill(prepaint.gutter, colors.panel));
        window.paint_quad(fill(
            Bounds::new(
                point(prepaint.gutter.origin.x + prepaint.gutter.size.width - px(1.), bounds.origin.y),
                size(px(1.), bounds.size.height),
            ),
            colors.border_subtle,
        ));
        for quad in prepaint.background_quads.drain(..) {
            window.paint_quad(quad);
        }
        let line_height = px(LINE_HEIGHT);
        for (origin, number) in &prepaint.numbers {
            number.paint(*origin, line_height, gpui::TextAlign::Left, None, window, cx).ok();
        }
        if let Some(placeholder) = &prepaint.placeholder {
            placeholder.paint(prepaint.text_origin, line_height, gpui::TextAlign::Left, None, window, cx).ok();
        }
        for (index, line) in prepaint.lines.iter().enumerate() {
            let origin = point(prepaint.text_origin.x, prepaint.text_origin.y + px((prepaint.first_line + index) as f32 * LINE_HEIGHT));
            line.paint(origin, line_height, gpui::TextAlign::Left, None, window, cx).ok();
        }
        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }
        let layout = EditorLayout {
            text_origin: prepaint.text_origin,
            first_line: prepaint.first_line,
            lines: std::mem::take(&mut prepaint.lines),
        };
        self.editor.update(cx, |editor, _| editor.layout = Some(layout));
    }
}
