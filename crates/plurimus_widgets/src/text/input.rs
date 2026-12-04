//! The single-line text input widget.
//!
//! [`TextField`] is the component an app spawns; the editing state lives
//! in [`TextInput`] beside it and the row is drawn by [`TextRow`], both
//! `plurimus_ui`'s. Keys are bound here rather than by ratatui-textarea's
//! keymap, which is what keeps the field's bindings deliberately aligned with
//! the multi-line editor's - the same chord moves by word in both - while
//! leaving the field free of ratatui-textarea entirely.

use bevy_ecs::bundle::Bundle;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::prelude::{Commands, Component, EntityEvent, Has, On, Query, Res, With, Without};
use bevy_input::ButtonState;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::tab_navigation::TabIndex;
use bevy_input_focus::{FocusLost, FocusedInput, InputFocus};
use plurimus_term::{Clipboard, PasteMessage, TerminalCursorStyle};

use crate::ValueChange;
use crate::fitted::{FittedLabel, LabelFrame};
use plurimus_core::UiWidget;
use plurimus_core::ratatui_core::buffer::Buffer;
use plurimus_core::ratatui_core::layout::{Position, Rect};
use plurimus_core::ratatui_core::style::Style;
use plurimus_core::ratatui_core::text::Line;
use plurimus_core::ratatui_core::widgets::Widget;
use plurimus_term::HeldModifiers;
use plurimus_ui::{
    ComputedDisabled, ComputedWidgetArea, Hovered, StylistDisabled, TextInput, TextInputAction,
    TextInputKeys, TextRow, UiTheme, WidgetCursor, first_bound,
};
use plurimus_ui::{StateQuery, Stylable, StylistCache, hashed_bits, observed};
use ratatui_widgets::clear::Clear;

/// A single-line editable text field. Edits mutate [`TextInput`] directly
/// and emit [`ValueChange<String>`]: `is_final: false` per edit, `true`
/// on submit and on focus loss.
///
/// Which keys edit and which submits is [`TextInputKeys`], required here and
/// defaulting to what the field always bound.
///
/// Shifted motions, `Ctrl+a` and the pointer select - a press places the
/// caret, a drag or a shifted press extends from it, and a double or triple
/// press takes a word or everything - and every edit replaces the selection.
/// `Ctrl+c`, `Ctrl+x` and `Ctrl+v` copy through
/// [`TerminalRequest`](plurimus_term::TerminalRequest) and paste
/// [`LastCopied`](plurimus_term::LastCopied), as the multi-line editor does;
/// a field carrying [`TextMask`] copies nothing. Losing focus ends the
/// selection.
///
/// The caret is drawn into the row while the field has focus and nothing is
/// selected, and its cell is published in the required [`WidgetCursor`], so
/// the terminal's own cursor sits on it too, selection or not. That cursor is a steady bar unless an app sets
/// another shape with [`WidgetCursor::with_style`], which the field keeps: a
/// block cursor drawn by inverting its cell would cancel the reversed caret
/// beneath it. A field given [`StylistDisabled`]
/// has its cell cleared, since an app drawing the row places its own caret.
#[derive(Component, Debug, Clone, Copy)]
#[require(
    Hovered,
    StylistCache,
    TextInput,
    TextInputKeys,
    WidgetCursor = WidgetCursor::nowhere().with_style(TerminalCursorStyle::SteadyBar),
)]
pub struct TextField;

/// Draws a [`TextField`] as one of this glyph per grapheme cluster, the
/// way a password field is drawn.
///
/// Only the drawn row is masked: [`TextInput`], [`ValueChange<String>`] and
/// [`Submit`] still carry the plaintext. The glyph is laid out like any other
/// cluster, so a double-width glyph takes two cells.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextMask(pub char);

/// A hint a [`TextField`] draws while its value is empty, focused or not,
/// with the caret over its first cell so typing replaces it in place.
///
/// The line's own span styles patch over the field's resolved style, so an
/// app dims it by styling the line, and it is cut by the theme's
/// [`TextOverflow`](plurimus_ui::TextOverflow). It is never the value:
/// [`TextMask`] does not mask it and nothing copies or submits it.
#[derive(Component, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextPlaceholder(pub Line<'static>);

/// A [`TextField`] was submitted with Enter, carrying the value at that
/// moment.
///
/// The final [`ValueChange<String>`] fires beside it, and again whenever the
/// field loses focus, so the two are indistinguishable to a consumer that
/// reads only that. Listening here is how committing an entry stays separate
/// from abandoning one.
#[derive(EntityEvent, Debug, Clone)]
#[non_exhaustive]
pub struct Submit {
    /// The submitted field.
    pub entity: Entity,
    /// The field's value at submission.
    pub value: String,
}

impl Submit {
    /// A submission of `entity` carrying `value`.
    #[must_use]
    pub const fn new(entity: Entity, value: String) -> Self {
        Self { entity, value }
    }
}

/// Spawn bundle for a single-line text field.
pub fn text_field(value: impl Into<String>) -> impl Bundle {
    (
        TextField,
        TextInput::new(value),
        TabIndex(0),
        UiWidget::default(),
    )
}

pub(crate) fn text_input_key(
    mut input: On<FocusedInput<KeyboardInput>>,
    held: HeldModifiers,
    mut fields: Query<
        (&mut TextInput, &TextInputKeys, Has<TextMask>),
        (With<TextField>, Without<ComputedDisabled>),
    >,
    mut clipboard: Clipboard,
    mut commands: Commands,
) {
    let field = input.focused_entity;
    let Ok((mut text, keys, is_masked)) = fields.get_mut(field) else {
        return;
    };
    if input.input.state != ButtonState::Pressed {
        return;
    }
    let held = held.get();
    // Compared whole rather than by length, since typing over a selection
    // can leave the length as it was.
    let before = text.value().to_owned();
    match first_bound(&keys.0, &input.input, held) {
        Some(TextInputAction::Submit) => {
            // One intent commits once, however long the key is held; it is
            // consumed either way, being the field's.
            if !input.input.repeat {
                emit(field, &text, true, &mut commands);
                commands.trigger(Submit::new(field, text.value().to_owned()));
            }
        }
        Some(action @ (TextInputAction::Copy | TextInputAction::Cut | TextInputAction::Paste)) => {
            apply_clipboard(action, &mut text, is_masked, &mut clipboard);
        }
        _ => {
            if !text.handle(keys, &input.input, held) {
                return;
            }
        }
    }
    input.propagate(false);
    if text.value() != before {
        emit(field, &text, false, &mut commands);
    }
}

/// Copy and cut refuse a masked field, whose value the app asked not to
/// show; with nothing selected, they send nothing.
fn apply_clipboard(
    action: TextInputAction,
    text: &mut TextInput,
    is_masked: bool,
    clipboard: &mut Clipboard,
) {
    if action == TextInputAction::Paste {
        if let Some(copied) = clipboard.last_copied() {
            text.paste(copied);
        }
        return;
    }
    if !is_masked {
        text.copy_selection(clipboard, action == TextInputAction::Cut);
    }
}

fn emit(field: Entity, text: &TextInput, is_final: bool, commands: &mut Commands) {
    commands.trigger(ValueChange {
        source: field,
        value: text.value().to_owned(),
        is_final,
    });
}

pub(crate) fn text_input_paste(
    mut input: On<FocusedInput<PasteMessage>>,
    mut fields: Query<&mut TextInput, (With<TextField>, Without<ComputedDisabled>)>,
    mut commands: Commands,
) {
    let field = input.focused_entity;
    let Ok(mut text) = fields.get_mut(field) else {
        return;
    };
    input.propagate(false);
    if text.paste(&input.input.0) {
        emit(field, &text, false, &mut commands);
    }
}

pub(crate) fn text_input_blur(
    lost: On<FocusLost>,
    mut fields: Query<&mut TextInput, With<TextField>>,
    mut commands: Commands,
) {
    if let Ok(mut text) = fields.get_mut(lost.entity) {
        text.clear_selection();
        emit(lost.entity, &text, true, &mut commands);
    }
}

pub(crate) fn style_text_inputs(
    theme: Res<UiTheme>,
    focus: Res<InputFocus>,
    mut fields: Query<
        (
            StateQuery,
            &TextInput,
            Option<&TextMask>,
            Option<&TextPlaceholder>,
            &ComputedWidgetArea,
            &mut StylistCache,
            &mut UiWidget,
            &mut WidgetCursor,
        ),
        Stylable<TextField>,
    >,
) {
    for (state, text, mask, placeholder, area, mut cache, mut widget, mut widget_cursor) in
        &mut fields
    {
        let width = area.0.width;
        let next = observed(state, &focus, hashed_bits((text, mask, placeholder, width)));
        if !cache.redraws(next, theme.is_changed()) {
            continue;
        }
        let row = text.row(mask.map(|TextMask(glyph)| *glyph));
        widget_cursor.cell = Some(Position::new(row.caret_column(width), 0));
        let style = next.style(&theme);
        let is_focused = next.state().focused;
        *widget = match placeholder.filter(|_| text.value().is_empty()) {
            Some(TextPlaceholder(hint)) => UiWidget::new(PlaceholderRow {
                hint: FittedLabel::new(hint, style, LabelFrame::PLAIN, theme.overflow),
                caret: is_focused.then_some(theme.caret),
            }),
            None => UiWidget::new(TextRow::new(row, style, is_focused, &theme)),
        };
    }
}

struct PlaceholderRow {
    hint: FittedLabel,
    caret: Option<Style>,
}

impl Widget for &PlaceholderRow {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        Clear.render(area, buffer);
        Widget::render(&self.hint, area, buffer);
        if let Some(caret) = self.caret {
            buffer.set_style(Rect::new(area.x, area.y, 1, 1).intersection(area), caret);
        }
    }
}

pub(crate) fn release_text_input_caret(
    taken: On<Add<StylistDisabled>>,
    mut fields: Query<&mut WidgetCursor, With<TextField>>,
) {
    if let Ok(mut widget_cursor) = fields.get_mut(taken.entity) {
        widget_cursor.cell = None;
    }
}
