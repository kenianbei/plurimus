//! A container with no rows - emptied, or never filled - is drawn and
//! measured as one with none, rather than left as it last was.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::ChildOf;
use plurimus_core::ratatui_core::buffer::Buffer;
use plurimus_core::ratatui_core::layout::{Constraint, Position, Rect, Size};
use plurimus_core::ratatui_core::style::{Color, Style};
use plurimus_core::{CorePlugin, TerminalCamera, TerminalSize};
use plurimus_test::{composed_frame, widget_content};
use plurimus_ui::{ScrollArea, ScrollOffset, UiArea, UiTheme};
use plurimus_widgets::{
    ActiveDescendant, TabBarLook, WidgetsPlugin, list_item, listbox, tab_bar, tab_item, table,
    table_row,
};

const AREA: Rect = Rect::new(0, 0, 12, 3);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(12, 6));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_rows(app: &mut App, list: Entity, labels: &[&'static str]) -> Vec<Entity> {
    labels
        .iter()
        .map(|label| {
            app.world_mut()
                .spawn((list_item(*label), ChildOf(list)))
                .id()
        })
        .collect()
}

fn despawn_all(app: &mut App, rows: Vec<Entity>) {
    for row in rows {
        app.world_mut().entity_mut(row).despawn();
    }
    app.update();
}

fn emptied_list(cursor_on_first: bool) -> String {
    let mut app = app();
    let list = app.world_mut().spawn((listbox(), UiArea::Fixed(AREA))).id();
    let rows = spawn_rows(&mut app, list, &["alpha", "beta"]);
    let cursor = cursor_on_first.then_some(rows[0]);
    app.world_mut()
        .entity_mut(list)
        .insert(ActiveDescendant(cursor));
    app.update();
    assert!(composed_frame(&app).contains("alpha"));

    despawn_all(&mut app, rows);
    composed_frame(&app)
}

#[test]
fn a_list_emptied_of_its_rows_draws_none() {
    for cursor_on_first in [true, false] {
        let frame = emptied_list(cursor_on_first);
        assert_eq!(frame.trim(), "", "cursor {cursor_on_first}:\n{frame}");
    }
}

#[test]
fn a_table_emptied_of_its_rows_draws_none() {
    let mut app = app();
    let widths = [Constraint::Length(6), Constraint::Length(6)];
    let table = app
        .world_mut()
        .spawn((table(widths), UiArea::Fixed(AREA)))
        .id();
    let rows = [["alpha", "one"], ["beta", "two"]].map(|cells| {
        app.world_mut()
            .spawn((table_row(cells), ChildOf(table)))
            .id()
    });
    app.update();
    assert!(composed_frame(&app).contains("alpha"));

    despawn_all(&mut app, rows.to_vec());
    let frame = composed_frame(&app);
    assert_eq!(frame.trim(), "", "{frame}");
}

#[test]
fn a_tab_bar_emptied_of_its_tabs_draws_no_divider() {
    let mut app = app();
    let bar = app
        .world_mut()
        .spawn((
            tab_bar(),
            TabBarLook::default().with_divider(Some("|".into())),
            UiArea::Fixed(Rect::new(0, 0, 12, 1)),
        ))
        .id();
    let tabs =
        ["One", "Two"].map(|label| app.world_mut().spawn((tab_item(label), ChildOf(bar))).id());
    app.update();
    app.update();
    assert!(composed_frame(&app).contains('|'));

    despawn_all(&mut app, tabs.to_vec());
    let frame = composed_frame(&app);
    assert_eq!(frame.trim(), "", "{frame}");
}

#[test]
fn a_scrolled_list_emptied_of_its_rows_has_no_extent_and_no_offset() {
    let mut app = app();
    let list = app
        .world_mut()
        .spawn((
            listbox(),
            UiArea::Fixed(AREA),
            ScrollArea::new(Size::new(12, 0)),
        ))
        .id();
    let labels = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let rows = spawn_rows(&mut app, list, &labels);
    app.world_mut()
        .entity_mut(list)
        .insert(ActiveDescendant(rows.last().copied()));
    app.update();
    app.update();
    let scrolled = app.world().get::<ScrollOffset>(list).unwrap().0;
    assert!(scrolled.y > 0, "the last row is revealed: {scrolled:?}");

    despawn_all(&mut app, rows);
    app.update();
    let extent = app.world().get::<ScrollArea>(list).unwrap().content_size;
    assert_eq!(extent.height, 0);
    let offset = app.world().get::<ScrollOffset>(list).unwrap().0;
    assert_eq!(offset, Position::ORIGIN);
}

#[test]
fn a_row_added_to_an_emptied_list_is_drawn() {
    let mut app = app();
    let list = app.world_mut().spawn((listbox(), UiArea::Fixed(AREA))).id();
    let rows = spawn_rows(&mut app, list, &["alpha"]);
    app.update();
    despawn_all(&mut app, rows);

    spawn_rows(&mut app, list, &["gamma"]);
    app.update();
    let frame = composed_frame(&app);
    assert!(
        frame.contains("gamma") && !frame.contains("alpha"),
        "{frame}"
    );
}

#[test]
fn a_list_that_never_had_a_row_draws_its_resting_style() {
    let mut app = app();
    app.world_mut().resource_mut::<UiTheme>().normal = Style::new().bg(Color::Blue);
    let list = app.world_mut().spawn((listbox(), UiArea::Fixed(AREA))).id();
    app.update();

    let mut buffer = Buffer::empty(AREA);
    widget_content(&app, list).render(AREA, &mut buffer);
    assert_eq!(buffer[(0, 0)].bg, Color::Blue);
}
