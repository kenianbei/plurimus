//! Cluster-correct rendering and cursor highlighting for `TextField`.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_input::keyboard::Key;
use bevy_input_focus::InputFocus;
use plurimus_core::UiWidget;
use plurimus_core::ratatui_core::buffer::Buffer;
use plurimus_core::ratatui_core::layout::Rect;
use plurimus_core::ratatui_core::style::{Color, Modifier, Style};
use plurimus_core::ratatui_core::text::Line;
use plurimus_core::{CorePlugin, FrameBuffer, TerminalCamera, TerminalRenderApp, TerminalSize};
use plurimus_test::{character, press_key, set_focus};
use plurimus_ui::ZIndex;
use plurimus_ui::{UiArea, UiTheme};
use plurimus_widgets::ratatui_widgets::paragraph::Paragraph;
use plurimus_widgets::{TextInput, TextMask, TextPlaceholder, WidgetsPlugin, text_field};

const ACCENT: &str = "e\u{301}";
const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
const WIDTH: u16 = 10;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(WIDTH, 1));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_field(app: &mut App, value: &str) -> Entity {
    let world = app.world_mut();
    let field = world
        .spawn((text_field(value), UiArea::Fixed(Rect::new(0, 0, WIDTH, 1))))
        .id();
    set_focus(app, field);
    field
}

fn frame(app: &mut App) -> Buffer {
    app.update();
    app.sub_app(TerminalRenderApp)
        .world()
        .resource::<FrameBuffer>()
        .0
        .clone()
}

fn symbols(buffer: &Buffer) -> Vec<String> {
    (0..WIDTH)
        .map(|x| buffer.cell((x, 0)).unwrap().symbol().to_owned())
        .collect()
}

fn reversed_columns(buffer: &Buffer) -> Vec<u16> {
    (0..WIDTH)
        .filter(|x| {
            buffer
                .cell((*x, 0))
                .unwrap()
                .style()
                .add_modifier
                .contains(Modifier::REVERSED)
        })
        .collect()
}

#[test]
fn a_combining_cluster_renders_into_one_cell() {
    let mut app = app();
    spawn_field(&mut app, ACCENT);
    press_key(&mut app, Key::Home);
    let buffer = frame(&mut app);
    assert_eq!(symbols(&buffer)[0], ACCENT, "the accent must survive");
}

#[test]
fn a_zwj_sequence_renders_as_one_symbol() {
    let mut app = app();
    spawn_field(&mut app, FAMILY);
    press_key(&mut app, Key::Home);
    let buffer = frame(&mut app);
    let cells = symbols(&buffer);
    assert_eq!(cells[0], FAMILY, "the whole sequence is one symbol");
    assert_eq!(cells[1], "", "its second column is a continuation");
    assert_eq!(cells[2], " ", "and it occupies only two columns");
}

#[test]
fn the_cursor_spans_a_wide_cluster() {
    let mut app = app();
    spawn_field(&mut app, FAMILY);
    press_key(&mut app, Key::Home);
    let buffer = frame(&mut app);
    assert_eq!(reversed_columns(&buffer), vec![0, 1]);
}

#[test]
fn the_cursor_is_one_cell_on_a_narrow_cluster() {
    let mut app = app();
    spawn_field(&mut app, "ab");
    press_key(&mut app, Key::Home);
    let buffer = frame(&mut app);
    assert_eq!(reversed_columns(&buffer), vec![0]);
}

#[test]
fn a_cursor_past_the_end_highlights_one_blank() {
    let mut app = app();
    spawn_field(&mut app, FAMILY);
    let buffer = frame(&mut app);
    assert_eq!(reversed_columns(&buffer), vec![2]);
}

#[test]
fn a_field_narrower_than_its_cursor_cluster_clips_the_caret() {
    let mut app = app();
    let field = spawn_field(&mut app, FAMILY);
    app.world_mut()
        .entity_mut(field)
        .insert(UiArea::Fixed(Rect::new(0, 0, 1, 1)));
    press_key(&mut app, Key::Home);
    let buffer = frame(&mut app);
    assert_eq!(reversed_columns(&buffer), vec![0]);
}

// A screenful of fields each drawing a block would claim each of them has
// the keys, when only one of them does.
#[test]
fn only_a_focused_field_draws_its_caret() {
    let mut app = app();
    spawn_field(&mut app, "ab");
    press_key(&mut app, Key::Home);
    assert_eq!(reversed_columns(&frame(&mut app)), vec![0]);

    app.world_mut().resource_mut::<InputFocus>().clear();
    let buffer = frame(&mut app);

    assert_eq!(reversed_columns(&buffer), []);
    assert_eq!(symbols(&buffer)[0], "a", "though the value stays drawn");
}

#[test]
fn the_theme_styles_the_caret() {
    let mut app = app();
    spawn_field(&mut app, "ab");
    press_key(&mut app, Key::Home);

    app.insert_resource(UiTheme::new().with_caret(Style::new().fg(Color::Red)));
    let buffer = frame(&mut app);

    assert_eq!(buffer.cell((0, 0)).unwrap().style().fg, Some(Color::Red));
    assert!(
        reversed_columns(&buffer).is_empty(),
        "the theme replaces the default rather than adding to it"
    );
}

const MASK: char = '\u{2022}';

fn spawn_masked(app: &mut App, value: &str, mask: char) -> Entity {
    let field = spawn_field(app, value);
    app.world_mut().entity_mut(field).insert(TextMask(mask));
    field
}

#[test]
fn a_mask_draws_one_glyph_per_cluster() {
    let mut app = app();
    spawn_masked(&mut app, &format!("a{ACCENT}{FAMILY}b"), MASK);
    let cells = symbols(&frame(&mut app));
    assert_eq!(
        cells[..5],
        ["\u{2022}", "\u{2022}", "\u{2022}", "\u{2022}", " "]
    );
}

// The cursor is a char index into the value, and the family alone is five
// chars, so it has to be counted in clusters to land on the masked row.
#[test]
fn a_masked_caret_lands_on_its_cluster() {
    let mut app = app();
    spawn_masked(&mut app, &format!("a{ACCENT}{FAMILY}b"), MASK);
    press_key(&mut app, Key::ArrowLeft);
    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(reversed_columns(&frame(&mut app)), vec![2]);
}

#[test]
fn removing_a_mask_repaints_the_value() {
    let mut app = app();
    let field = spawn_masked(&mut app, "secret", MASK);
    assert_eq!(symbols(&frame(&mut app))[0], "\u{2022}");

    app.world_mut().entity_mut(field).remove::<TextMask>();
    assert_eq!(symbols(&frame(&mut app))[0], "s");
}

#[test]
fn a_wide_mask_glyph_takes_two_cells() {
    let mut app = app();
    spawn_masked(&mut app, "ab", '\u{FF0A}');
    let cells = symbols(&frame(&mut app));
    assert_eq!(cells[..5], ["\u{FF0A}", "", "\u{FF0A}", "", " "]);
}

fn edit(app: &mut App, field: Entity, change: impl FnOnce(&mut TextInput)) {
    change(&mut app.world_mut().get_mut::<TextInput>(field).unwrap());
}

// The cursor ends the selection at column 2, outside it: a caret drawn
// there would be a third reversed cell.
#[test]
fn a_selection_reverses_its_clusters_in_place_of_the_caret() {
    let mut app = app();
    let field = spawn_field(&mut app, "abcdef");
    edit(&mut app, field, |text| {
        text.move_start();
        text.select_to(2);
    });
    assert_eq!(reversed_columns(&frame(&mut app)), vec![0, 1]);

    edit(&mut app, field, TextInput::clear_selection);
    assert_eq!(
        reversed_columns(&frame(&mut app)),
        vec![2],
        "the caret comes back with the selection gone"
    );
}

#[test]
fn a_selection_past_the_window_is_clipped_to_it() {
    let mut app = app();
    let field = spawn_field(&mut app, "abcdefghijklmno");
    edit(&mut app, field, TextInput::select_all);
    assert_eq!(
        reversed_columns(&frame(&mut app)),
        (0..WIDTH - 1).collect::<Vec<_>>(),
        "the window ends on the blank after the value, which is not selected"
    );
}

// Selecting over the family is six chars but two masked glyphs.
#[test]
fn a_masked_selection_covers_its_clusters() {
    let mut app = app();
    let field = spawn_masked(&mut app, &format!("a{FAMILY}b"), MASK);
    edit(&mut app, field, |text| {
        text.move_start();
        text.select_to(2);
    });
    assert_eq!(reversed_columns(&frame(&mut app)), vec![0, 1]);
}

#[test]
fn the_theme_styles_the_selection() {
    let mut app = app();
    let field = spawn_field(&mut app, "ab");
    edit(&mut app, field, TextInput::select_all);

    app.insert_resource(UiTheme::new().with_selection(Style::new().bg(Color::Blue)));
    let buffer = frame(&mut app);

    assert_eq!(buffer.cell((1, 0)).unwrap().style().bg, Some(Color::Blue));
    assert_eq!(reversed_columns(&buffer), []);
}

const HINT: &str = "search";

fn spawn_hinted(app: &mut App, value: &str) -> Entity {
    let field = spawn_field(app, value);
    app.world_mut()
        .entity_mut(field)
        .insert(TextPlaceholder(Line::from(HINT)));
    field
}

fn text(buffer: &Buffer) -> String {
    symbols(buffer).concat().trim_end().to_owned()
}

#[test]
fn an_empty_field_draws_its_placeholder_under_the_caret() {
    let mut app = app();
    spawn_hinted(&mut app, "");
    let buffer = frame(&mut app);
    assert_eq!(text(&buffer), HINT);
    assert_eq!(reversed_columns(&buffer), vec![0]);
}

#[test]
fn typing_replaces_the_placeholder() {
    let mut app = app();
    spawn_hinted(&mut app, "");
    press_key(&mut app, character('a'));
    assert_eq!(text(&frame(&mut app)), "a");
}

#[test]
fn a_field_with_a_value_hides_its_placeholder() {
    let mut app = app();
    spawn_hinted(&mut app, "x");
    assert_eq!(text(&frame(&mut app)), "x");
}

#[test]
fn a_mask_leaves_the_placeholder_readable() {
    let mut app = app();
    let field = spawn_hinted(&mut app, "");
    app.world_mut().entity_mut(field).insert(TextMask('*'));
    assert_eq!(text(&frame(&mut app)), HINT);
}

#[test]
fn an_unfocused_placeholder_draws_no_caret() {
    let mut app = app();
    spawn_hinted(&mut app, "");
    app.world_mut().resource_mut::<InputFocus>().clear();
    let buffer = frame(&mut app);
    assert_eq!(text(&buffer), HINT);
    assert_eq!(reversed_columns(&buffer), Vec::<u16>::new());
}

#[test]
fn a_placeholder_covers_what_is_beneath_its_row() {
    let mut app = app();
    app.world_mut().spawn((
        UiWidget::new(Paragraph::new("#".repeat(usize::from(WIDTH)))),
        UiArea::Fixed(Rect::new(0, 0, WIDTH, 1)),
        ZIndex(-1),
    ));
    spawn_hinted(&mut app, "");
    assert_eq!(text(&frame(&mut app)), HINT);
}
