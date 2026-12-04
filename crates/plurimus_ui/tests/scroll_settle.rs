//! A `ScrollOffset` stays inside what it scrolls when the area or the content
//! moves under it, and a reveal sent while the area is empty lands once it
//! has room.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{On, ResMut, Resource};
use plurimus_core::ratatui_core::layout::{Position, Rect, Size};
use plurimus_core::{CorePlugin, Hidden, Propagate, TerminalCamera, TerminalSize};
use plurimus_test::scroll_at;
use plurimus_ui::tui_scrollview::ScrollbarVisibility;
use plurimus_ui::{
    ScrollArea, ScrollIntoView, ScrollOffset, UiArea, UiPlugin, UiWidget, ValueChange,
};
use ratatui_widgets::paragraph::Paragraph;

const AREA: Rect = Rect::new(0, 0, 10, 3);
const CONTENT: Size = Size::new(10, 10);

#[derive(Resource, Default)]
struct OffsetChanges(Vec<Position>);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, UiPlugin));
    app.insert_resource(TerminalSize::new(20, 10));
    app.init_resource::<OffsetChanges>();
    app.add_observer(
        |change: On<ValueChange<Position>>, mut log: ResMut<OffsetChanges>| {
            log.0.push(change.value);
        },
    );
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_scrolled(app: &mut App) -> Entity {
    let scrolled = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("content")),
            UiArea::Fixed(AREA),
            ScrollArea::new(CONTENT).with_scrollbars(ScrollbarVisibility::Never),
        ))
        .id();
    app.update();
    scrolled
}

fn offset_of(app: &App, entity: Entity) -> Position {
    app.world().get::<ScrollOffset>(entity).unwrap().0
}

fn scroll_to_bottom(app: &mut App, entity: Entity) {
    app.world_mut()
        .entity_mut(entity)
        .insert(ScrollOffset(Position::new(0, 7)));
    app.update();
}

#[test]
fn a_growing_area_takes_back_an_offset_it_no_longer_allows() {
    let mut app = app();
    let scrolled = spawn_scrolled(&mut app);
    scroll_to_bottom(&mut app, scrolled);

    app.world_mut()
        .entity_mut(scrolled)
        .insert(UiArea::Fixed(Rect::new(0, 0, 10, 8)));
    app.update();

    assert_eq!(offset_of(&app, scrolled), Position::new(0, 2));
    assert_eq!(
        app.world().resource::<OffsetChanges>().0,
        [Position::new(0, 2)],
        "the correction is reported like any other move"
    );
}

#[test]
fn shrinking_content_takes_back_an_offset_past_its_end() {
    let mut app = app();
    let scrolled = spawn_scrolled(&mut app);
    scroll_to_bottom(&mut app, scrolled);

    app.world_mut()
        .entity_mut(scrolled)
        .get_mut::<ScrollArea>()
        .unwrap()
        .content_size = Size::new(10, 5);
    app.update();

    assert_eq!(offset_of(&app, scrolled), Position::new(0, 2));
}

#[test]
fn a_resize_that_still_fits_keeps_where_the_wheel_left_it() {
    let mut app = app();
    let scrolled = spawn_scrolled(&mut app);
    for _ in 0..3 {
        scroll_at(&mut app, 1, 1, 1);
    }

    app.world_mut()
        .entity_mut(scrolled)
        .insert(UiArea::Fixed(Rect::new(0, 0, 10, 4)));
    app.update();

    assert_eq!(offset_of(&app, scrolled), Position::new(0, 3));
}

#[test]
fn a_reveal_while_hidden_lands_when_the_area_is_shown() {
    let mut app = app();
    let scrolled = spawn_scrolled(&mut app);
    app.world_mut()
        .entity_mut(scrolled)
        .insert(Propagate(Hidden));
    app.update();

    app.world_mut().trigger(ScrollIntoView {
        entity: scrolled,
        target: Rect::new(0, 6, 1, 1),
    });
    app.update();
    assert_eq!(
        offset_of(&app, scrolled),
        Position::ORIGIN,
        "nothing to reveal into while hidden"
    );

    app.world_mut()
        .entity_mut(scrolled)
        .remove::<Propagate<Hidden>>();
    app.update();

    assert_eq!(offset_of(&app, scrolled), Position::new(0, 4));
}

#[test]
fn an_offset_written_past_the_end_lands_on_the_end() {
    let mut app = app();
    let scrolled = spawn_scrolled(&mut app);

    app.world_mut()
        .entity_mut(scrolled)
        .insert(ScrollOffset(Position::new(5, 50)));
    app.update();

    assert_eq!(offset_of(&app, scrolled), Position::new(0, 7));
}
