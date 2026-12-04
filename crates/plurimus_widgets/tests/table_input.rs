//! What a `Table` does with keys and clicks: cursor movement in each
//! selection mode, remapped bindings, and column hit testing.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, Resource};
use bevy_input::keyboard::Key;
use plurimus_core::ratatui_core::layout::{Constraint, Position, Rect, Size};
use plurimus_core::{CorePlugin, TerminalCamera, TerminalSize};
use plurimus_test::{character, click, press_key, repeat_key, set_focus};
use plurimus_ui::{Checked, InteractionDisabled, ScrollArea, ScrollOffset, UiArea, ValueChange};
use plurimus_widgets::ActiveDescendant;
use plurimus_widgets::{
    ActiveColumn, TableAction, TableCursor, TableHeaderClick, TableKeys, TableMultiSelect,
    TablePosition, TableSelection, WidgetsPlugin, table, table_footer, table_header, table_row,
    table_self_update,
};

const AREA: Rect = Rect::new(0, 0, 20, 6);

#[derive(Resource, Default)]
struct Selected(Vec<TablePosition>);

#[derive(Resource, Default)]
struct HeaderClicks(Vec<usize>);

fn app(mode: TableSelection) -> (App, Entity, [Entity; 3]) {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(20, 6));
    app.init_resource::<Selected>();
    app.init_resource::<HeaderClicks>();
    app.world_mut().spawn(TerminalCamera::default());
    app.add_observer(
        |change: On<ValueChange<TablePosition>>,
         mut selected: bevy_ecs::prelude::ResMut<Selected>| {
            selected.0.push(change.value);
        },
    );
    app.add_observer(
        |click: On<TableHeaderClick>, mut clicks: bevy_ecs::prelude::ResMut<HeaderClicks>| {
            clicks.0.push(click.column);
        },
    );

    let world = app.world_mut();
    let table = world
        .spawn((
            table([Constraint::Length(6), Constraint::Length(6)]),
            mode,
            UiArea::Fixed(AREA),
        ))
        .id();
    world.spawn((table_header(["name", "date"]), ChildOf(table)));
    let rows = [
        world
            .spawn((table_row(["ann", "may"]), ChildOf(table)))
            .id(),
        world.spawn((table_row(["bo", "jun"]), ChildOf(table))).id(),
        world.spawn((table_row(["cy", "jul"]), ChildOf(table))).id(),
    ];
    world.spawn((table_footer(["total", "3"]), ChildOf(table)));
    set_focus(&mut app, table);
    app.update();
    (app, table, rows)
}

fn cursor(app: &App, table: Entity) -> Option<Entity> {
    app.world().entity(table).get::<ActiveDescendant>()?.0
}

fn column(app: &App, table: Entity) -> Option<usize> {
    app.world().entity(table).get::<ActiveColumn>()?.0
}

#[test]
fn the_arrows_walk_the_body_rows() {
    let (mut app, table, rows) = app(TableSelection::Row);

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(
        cursor(&app, table),
        Some(rows[0]),
        "the first press lands on the first row"
    );
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(
        cursor(&app, table),
        Some(rows[1]),
        "and the next moves down"
    );
    press_key(&mut app, Key::ArrowUp);
    assert_eq!(cursor(&app, table), Some(rows[0]), "and up again");
}

#[test]
fn home_and_end_jump_to_the_ends_of_the_body() {
    let (mut app, table, rows) = app(TableSelection::Row);

    press_key(&mut app, Key::End);
    assert_eq!(
        cursor(&app, table),
        Some(rows[2]),
        "End is the last body row, not the footer"
    );
    press_key(&mut app, Key::Home);
    assert_eq!(
        cursor(&app, table),
        Some(rows[0]),
        "Home is the first, not the header"
    );
}

#[test]
fn a_page_key_moves_by_the_visible_body_height() {
    let (mut app, table, rows) = app(TableSelection::Row);

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::PageDown);
    assert_eq!(
        cursor(&app, table),
        Some(rows[2]),
        "four body rows fit in six, so a page clamps to the last row"
    );
    press_key(&mut app, Key::PageUp);
    assert_eq!(cursor(&app, table), Some(rows[0]), "and back to the first");
}

#[test]
fn the_bindings_are_the_apps_to_replace() {
    let (mut app, table, rows) = app(TableSelection::Row);
    app.world_mut().entity_mut(table).insert(TableKeys(vec![
        (Key::Character("j".into()).into(), TableAction::RowNext),
        (Key::Character("k".into()).into(), TableAction::RowPrev),
    ]));

    press_key(&mut app, character('j'));
    press_key(&mut app, character('j'));
    assert_eq!(cursor(&app, table), Some(rows[1]), "j walks down");
    press_key(&mut app, character('k'));
    assert_eq!(cursor(&app, table), Some(rows[0]), "k walks up");

    press_key(&mut app, Key::ArrowDown);
    assert_eq!(
        cursor(&app, table),
        Some(rows[0]),
        "and the arrows no longer move a table that unbound them"
    );
}

#[test]
fn enter_selects_the_cursor_row() {
    let (mut app, _, rows) = app(TableSelection::Row);

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);

    let selected = &app.world().resource::<Selected>().0;
    assert_eq!(
        selected.last(),
        Some(&TablePosition {
            row: Some(rows[0]),
            column: None
        }),
        "row mode reports the row and no column"
    );
}

#[test]
fn column_mode_walks_columns_and_reports_no_row() {
    let (mut app, table, _) = app(TableSelection::Column);

    press_key(&mut app, Key::ArrowRight);
    assert_eq!(
        column(&app, table),
        Some(0),
        "the first press lands on the first column"
    );
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(column(&app, table), Some(1), "and the next moves right");
    press_key(&mut app, Key::Enter);

    let selected = &app.world().resource::<Selected>().0;
    assert_eq!(
        selected.last(),
        Some(&TablePosition {
            row: None,
            column: Some(1)
        }),
        "column mode reports the column and no row"
    );
}

#[test]
fn cell_mode_reports_both_coordinates() {
    let (mut app, _, rows) = app(TableSelection::Cell);

    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::ArrowRight);
    press_key(&mut app, Key::Enter);

    let selected = &app.world().resource::<Selected>().0;
    assert_eq!(
        selected.last(),
        Some(&TablePosition {
            row: Some(rows[0]),
            column: Some(0)
        }),
        "cell mode reports the row and the column together"
    );
}

#[test]
fn a_row_mode_table_ignores_the_column_keys() {
    let (mut app, table, _) = app(TableSelection::Row);

    press_key(&mut app, Key::ArrowRight);
    assert_eq!(
        column(&app, table),
        None,
        "a row cursor has no column to move"
    );
}

#[test]
fn a_click_selects_the_row_under_the_pointer() {
    let (mut app, table, rows) = app(TableSelection::Row);

    click(&mut app, 2, 2);
    assert_eq!(
        cursor(&app, table),
        Some(rows[1]),
        "the header takes the first line, so the second body row is at y=2"
    );
}

#[test]
fn a_click_on_the_footer_selects_nothing() {
    let (mut app, table, _) = app(TableSelection::Row);

    click(&mut app, 2, 5);
    assert_eq!(
        cursor(&app, table),
        None,
        "the footer band is not a row, even where a longer body would reach"
    );
}

// With a zero-width cursor symbol the gutter never appears, so these
// boundaries are the column layout alone: two six-cell columns, one of
// spacing between them.
#[test]
fn a_click_finds_the_column_it_landed_in() {
    let (mut app, table, _) = app(TableSelection::Cell);
    app.world_mut()
        .entity_mut(table)
        .insert(TableCursor("".into()));

    for (x, expected) in [(0, 0), (5, 0), (7, 1), (12, 1)] {
        click(&mut app, x, 1);
        assert_eq!(
            column(&app, table),
            Some(expected),
            "x={x} lands in column {expected}"
        );
    }
}

#[test]
fn the_cursor_gutter_shifts_the_columns_it_is_drawn_in() {
    let (mut app, table, _) = app(TableSelection::Cell);

    click(&mut app, 7, 1);
    assert_eq!(
        column(&app, table),
        Some(1),
        "with no cursor yet, no gutter is reserved"
    );

    // A row is selected now, so ratatui reserves the symbol's two cells and
    // every column sits two further right.
    click(&mut app, 7, 1);
    assert_eq!(
        column(&app, table),
        Some(0),
        "the same x now lands in the first column, shifted by the gutter"
    );
}

#[test]
fn an_empty_cursor_symbol_reserves_no_gutter() {
    let (mut app, table, _) = app(TableSelection::Cell);
    app.world_mut()
        .entity_mut(table)
        .insert(TableCursor("".into()));

    click(&mut app, 7, 1);
    click(&mut app, 7, 1);
    assert_eq!(
        column(&app, table),
        Some(1),
        "a zero-width symbol leaves the columns where they were"
    );
}

#[test]
fn a_header_click_reports_its_column_and_selects_nothing() {
    let (mut app, table, _) = app(TableSelection::Row);

    click(&mut app, 8, 0);

    assert_eq!(
        app.world().resource::<HeaderClicks>().0.last(),
        Some(&1),
        "the header reports the column under the pointer"
    );
    assert_eq!(cursor(&app, table), None, "and moves no cursor");
}

#[test]
fn a_disabled_table_takes_neither_keys_nor_clicks() {
    let (mut app, table, _) = app(TableSelection::Row);
    app.world_mut()
        .entity_mut(table)
        .insert(InteractionDisabled);

    press_key(&mut app, Key::ArrowDown);
    click(&mut app, 2, 2);

    assert_eq!(cursor(&app, table), None, "no cursor moved");
    assert!(
        app.world().resource::<Selected>().0.is_empty(),
        "and nothing was selected"
    );
}

fn checked_rows(app: &App, rows: [Entity; 3]) -> Vec<bool> {
    rows.iter()
        .map(|&row| app.world().entity(row).contains::<Checked>())
        .collect()
}

#[test]
fn self_update_moves_checked_among_the_rows() {
    let (mut app, _, rows) = app(TableSelection::Row);
    app.add_observer(table_self_update);

    click(&mut app, 2, 1);
    assert_eq!(checked_rows(&app, rows), [true, false, false]);
    click(&mut app, 2, 2);
    assert_eq!(
        checked_rows(&app, rows),
        [false, true, false],
        "single select moves it rather than adding"
    );
}

#[test]
fn multi_select_toggles_instead_of_moving() {
    let (mut app, table, rows) = app(TableSelection::Row);
    app.add_observer(table_self_update);
    app.world_mut().entity_mut(table).insert(TableMultiSelect);

    click(&mut app, 2, 1);
    click(&mut app, 2, 2);
    assert_eq!(
        checked_rows(&app, rows),
        [true, true, false],
        "both rows stay checked"
    );
    click(&mut app, 2, 2);
    assert_eq!(
        checked_rows(&app, rows),
        [true, false, false],
        "and clicking one again clears it"
    );
}

// The other column tests use positions worked out by hand, which would still
// pass if ratatui moved its columns and every click landed one over. This one
// reads where the cells rendered, so it fails if the two ever part.
#[test]
fn the_hit_test_agrees_with_where_the_cells_rendered() {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(20, 6));
    app.world_mut().spawn(TerminalCamera::default());
    let world = app.world_mut();
    let table = world
        .spawn((
            table([Constraint::Length(6), Constraint::Length(6)]),
            TableSelection::Cell,
            TableCursor("".into()),
            UiArea::Fixed(AREA),
        ))
        .id();
    world.spawn((table_row(["aaa", "bbb"]), ChildOf(table)));
    app.update();

    let frame = plurimus_test::composed_frame(&app);
    let row = frame.lines().next().expect("the rendered row");
    let first = row.find('a').expect("the first column's text");
    let second = row.find('b').expect("the second column's text");

    for (x, expected) in [(first, 0), (second, 1)] {
        click(&mut app, u16::try_from(x).expect("a cell column"), 0);
        assert_eq!(
            column(&app, table),
            Some(expected),
            "clicking where column {expected} is drawn selects it: {row:?}"
        );
    }
}

// Autorepeat moves a cursor but must not re-select, the rule every
// activation follows.
#[test]
fn a_held_key_repeats_movement_but_not_selection() {
    let (mut app, table, rows) = app(TableSelection::Row);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    let selections = app.world().resource::<Selected>().0.len();

    repeat_key(&mut app, Key::Enter);
    assert_eq!(
        app.world().resource::<Selected>().0.len(),
        selections,
        "a repeated Enter selects nothing further"
    );

    repeat_key(&mut app, Key::ArrowDown);
    assert_eq!(
        cursor(&app, table),
        Some(rows[1]),
        "but a repeated arrow still moves the cursor"
    );
}

// A table's content is as wide as its area, so it never scrolls sideways: an
// offset written past that settles back before the click resolves against it.
#[test]
fn a_sideways_offset_settles_before_a_header_click_resolves() {
    let (mut app, table, _) = app(TableSelection::Row);
    app.world_mut().entity_mut(table).insert((
        ScrollArea::new(Size::new(40, 6)),
        ScrollOffset(Position::new(6, 0)),
    ));
    app.update();

    click(&mut app, 2, 0);

    assert_eq!(
        app.world().get::<ScrollOffset>(table).unwrap().0.x,
        0,
        "the row sync narrows the content to the area"
    );
    assert_eq!(
        app.world().resource::<HeaderClicks>().0.last(),
        Some(&0),
        "so screen x=2 is the first column, as drawn"
    );
}
