//! A list's or a table's offset stays inside what is drawn: a cursor moved
//! while the container is hidden is revealed when it is shown, and an area or
//! a row count that changes under the offset clamps it in the same frame.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::ChildOf;
use plurimus_core::ratatui_core::layout::{Constraint, Position, Rect, Size};
use plurimus_core::{CorePlugin, Hidden, Propagate, TerminalCamera, TerminalSize};
use plurimus_test::{scroll_at, send_press_at};
use plurimus_ui::{ScrollArea, ScrollOffset, UiArea};
use plurimus_widgets::{ActiveDescendant, WidgetsPlugin, list_item, listbox, table, table_row};

const AREA: Rect = Rect::new(0, 0, 20, 10);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(20, 20));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_list(app: &mut App, rows: usize) -> (Entity, Vec<Entity>) {
    let world = app.world_mut();
    let list = world
        .spawn((listbox(), UiArea::Fixed(AREA), ScrollArea::new(Size::ZERO)))
        .id();
    let items = (0..rows)
        .map(|row| {
            world
                .spawn((list_item(format!("row{row}")), ChildOf(list)))
                .id()
        })
        .collect();
    app.update();
    (list, items)
}

fn offset_of(app: &App, entity: Entity) -> Position {
    app.world().get::<ScrollOffset>(entity).unwrap().0
}

fn hide(app: &mut App, entity: Entity) {
    app.world_mut().entity_mut(entity).insert(Propagate(Hidden));
    app.update();
}

fn show(app: &mut App, entity: Entity) {
    app.world_mut()
        .entity_mut(entity)
        .remove::<Propagate<Hidden>>();
    app.update();
}

fn point(app: &mut App, container: Entity, row: Entity) {
    app.world_mut()
        .entity_mut(container)
        .insert(ActiveDescendant(Some(row)));
    app.update();
}

#[test]
fn a_cursor_moved_while_a_list_is_hidden_is_revealed_when_it_is_shown() {
    let mut app = app();
    let (list, items) = spawn_list(&mut app, 30);
    hide(&mut app, list);

    point(&mut app, list, items[10]);
    show(&mut app, list);

    assert_eq!(
        offset_of(&app, list),
        Position::new(0, 1),
        "row 10 is the last of the ten rows shown, and the list is not scrolled sideways"
    );
}

#[test]
fn a_click_after_a_list_grows_lands_on_the_row_drawn_under_it() {
    let mut app = app();
    let (list, items) = spawn_list(&mut app, 15);
    point(&mut app, list, items[14]);
    assert_eq!(offset_of(&app, list), Position::new(0, 5));

    app.world_mut()
        .entity_mut(list)
        .insert(UiArea::Fixed(Rect::new(0, 0, 20, 20)));
    app.update();
    send_press_at(&mut app, 2, 0);

    assert_eq!(offset_of(&app, list), Position::ORIGIN);
    assert_eq!(
        app.world().get::<ActiveDescendant>(list).unwrap().0,
        Some(items[0])
    );
}

#[test]
fn removing_rows_clamps_the_offset_in_the_same_frame() {
    let mut app = app();
    let (list, items) = spawn_list(&mut app, 30);
    for _ in 0..20 {
        scroll_at(&mut app, 2, 2, 1);
    }
    assert_eq!(offset_of(&app, list), Position::new(0, 20));

    for &row in &items[15..] {
        app.world_mut().entity_mut(row).despawn();
    }
    app.update();

    assert_eq!(offset_of(&app, list), Position::new(0, 5));
}

#[test]
fn a_cursor_moved_while_a_table_is_hidden_is_revealed_when_it_is_shown() {
    let mut app = app();
    let world = app.world_mut();
    let table = world
        .spawn((
            table([Constraint::Length(6)]),
            UiArea::Fixed(AREA),
            ScrollArea::new(Size::ZERO),
        ))
        .id();
    let rows: Vec<Entity> = (0..30)
        .map(|row| {
            world
                .spawn((table_row([format!("row{row}")]), ChildOf(table)))
                .id()
        })
        .collect();
    app.update();
    hide(&mut app, table);

    point(&mut app, table, rows[10]);
    show(&mut app, table);

    assert_eq!(offset_of(&app, table), Position::new(0, 1));
}

#[test]
fn a_cursor_moved_as_a_list_is_shown_outranks_one_moved_while_hidden() {
    let mut app = app();
    let (list, items) = spawn_list(&mut app, 30);
    hide(&mut app, list);
    point(&mut app, list, items[20]);

    app.world_mut()
        .entity_mut(list)
        .insert(ActiveDescendant(Some(items[0])));
    show(&mut app, list);

    assert_eq!(
        offset_of(&app, list),
        Position::ORIGIN,
        "the cursor revealed on the frame it shows is the last reveal"
    );
}
