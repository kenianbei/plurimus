//! The one draw and pick order, read back as each entity's `UiStackIndex`.

use bevy_app::{App, PostUpdate};
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{Commands, IntoScheduleConfigs, Query, With};
use bevy_ui::Node;
use plurimus_core::{CorePlugin, TerminalCamera, TerminalSize, UiWidget};
use plurimus_ui::{GlobalZIndex, UiPlugin, UiStackIndex, UiSystems, ZIndex};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, UiPlugin));
    app.insert_resource(TerminalSize::new(20, 8));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn index(app: &App, entity: Entity) -> u32 {
    app.world().get::<UiStackIndex>(entity).expect("stacked").0
}

/// The entities named, lowest in the stack first.
fn stacked<const N: usize>(app: &App, named: [(&'static str, Entity); N]) -> Vec<&'static str> {
    let mut placed = named.map(|(name, entity)| (index(app, entity), name));
    placed.sort_unstable();
    placed.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn roots_stack_by_global_z_then_z_then_spawn_order() {
    let mut app = app();
    let world = app.world_mut();
    let first = world.spawn(UiWidget::default()).id();
    let second = world.spawn(UiWidget::default()).id();
    let raised = world.spawn((UiWidget::default(), ZIndex(1))).id();
    let sunk = world.spawn((UiWidget::default(), GlobalZIndex(-1))).id();
    let lifted = world
        .spawn((UiWidget::default(), GlobalZIndex(1), ZIndex(-5)))
        .id();
    let last = world.spawn(UiWidget::default()).id();
    app.update();
    assert_eq!(
        stacked(
            &app,
            [
                ("first", first),
                ("second", second),
                ("raised", raised),
                ("sunk", sunk),
                ("lifted", lifted),
                ("last", last),
            ]
        ),
        ["sunk", "first", "second", "last", "raised", "lifted"]
    );
}

#[test]
fn a_child_stands_over_its_parent_and_siblings_by_z_then_child_order() {
    let mut app = app();
    let world = app.world_mut();
    let parent = world.spawn(UiWidget::default()).id();
    let early = world.spawn((UiWidget::default(), ChildOf(parent))).id();
    let raised = world
        .spawn((UiWidget::default(), ChildOf(parent), ZIndex(1)))
        .id();
    let late = world.spawn((UiWidget::default(), ChildOf(parent))).id();
    let grandchild = world.spawn((UiWidget::default(), ChildOf(early))).id();
    let neighbour = world.spawn(UiWidget::default()).id();
    let moved_first = world.spawn(UiWidget::default()).id();
    world.entity_mut(parent).insert_children(0, &[moved_first]);
    app.update();
    assert_eq!(
        stacked(
            &app,
            [
                ("moved_first", moved_first),
                ("parent", parent),
                ("early", early),
                ("raised", raised),
                ("late", late),
                ("grandchild", grandchild),
                ("neighbour", neighbour),
            ]
        ),
        [
            "parent",
            "moved_first",
            "early",
            "grandchild",
            "late",
            "raised",
            "neighbour"
        ]
    );
}

#[test]
fn a_global_z_child_leaves_its_parents_subtree() {
    let mut app = app();
    let world = app.world_mut();
    let parent = world.spawn(UiWidget::default()).id();
    let popup = world
        .spawn((UiWidget::default(), ChildOf(parent), GlobalZIndex(1)))
        .id();
    let row = world.spawn((UiWidget::default(), ChildOf(popup))).id();
    let sibling = world.spawn((UiWidget::default(), ChildOf(parent))).id();
    let neighbour = world.spawn(UiWidget::default()).id();
    app.update();
    assert_eq!(
        stacked(
            &app,
            [
                ("parent", parent),
                ("popup", popup),
                ("row", row),
                ("sibling", sibling),
                ("neighbour", neighbour),
            ]
        ),
        ["parent", "sibling", "neighbour", "popup", "row"]
    );
}

#[test]
fn an_entity_that_is_neither_node_nor_widget_is_still_a_level() {
    let mut app = app();
    let world = app.world_mut();
    let root = world.spawn(Node::default()).id();
    let before = world.spawn((UiWidget::default(), ChildOf(root))).id();
    let holder = world.spawn(ChildOf(root)).id();
    let held = world.spawn((UiWidget::default(), ChildOf(holder))).id();
    let after = world.spawn((UiWidget::default(), ChildOf(root))).id();
    let lifted_holder = world.spawn(GlobalZIndex(1)).id();
    let lifted = world
        .spawn((UiWidget::default(), ChildOf(lifted_holder)))
        .id();
    let top = world.spawn((UiWidget::default(), GlobalZIndex(2))).id();
    app.update();
    assert_eq!(
        stacked(
            &app,
            [
                ("root", root),
                ("before", before),
                ("held", held),
                ("after", after),
                ("lifted", lifted),
                ("top", top),
            ]
        ),
        ["root", "before", "held", "after", "lifted", "top"]
    );
    assert!(app.world().get::<UiStackIndex>(holder).is_none());
}

#[test]
fn a_node_that_is_also_a_widget_takes_two_positions_and_holds_the_higher() {
    let mut app = app();
    let world = app.world_mut();
    let node = world.spawn(Node::default()).id();
    let both = world.spawn((Node::default(), UiWidget::default())).id();
    let widget = world.spawn(UiWidget::default()).id();
    app.update();
    assert_eq!(
        [index(&app, node), index(&app, both), index(&app, widget)],
        [1, 3, 4]
    );
}

#[test]
fn an_order_written_before_the_stack_set_lands_the_same_frame() {
    fn lift(mut commands: Commands, widgets: Query<Entity, With<Lifted>>) {
        for entity in &widgets {
            commands.entity(entity).insert(GlobalZIndex(1));
        }
    }
    #[derive(bevy_ecs::prelude::Component)]
    struct Lifted;

    let mut app = app();
    app.add_systems(PostUpdate, lift.before(UiSystems::Stack));
    let world = app.world_mut();
    let lifted = world.spawn((UiWidget::default(), Lifted)).id();
    let plain = world.spawn(UiWidget::default()).id();
    app.update();
    assert_eq!(
        stacked(&app, [("lifted", lifted), ("plain", plain)]),
        ["plain", "lifted"]
    );
}
