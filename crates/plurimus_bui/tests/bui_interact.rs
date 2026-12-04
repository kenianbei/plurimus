//! Upstream widgets on `bevy_ui` nodes, picked through the terminal's mouse.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_input::keyboard::Key;
use bevy_input_focus::InputFocus;
use bevy_input_focus::tab_navigation::TabIndex;
use bevy_math::Vec3;
use bevy_ui::widget::Text;
use bevy_ui::{FlexDirection, Node, PositionType, UiRect, Val};
use plurimus_bui::BuiPlugin;
use plurimus_bui::bevy_ui_widgets::Button;
use plurimus_core::ratatui_core::layout::Rect;
use plurimus_core::{CorePlugin, TerminalCamera, TerminalSize, UiArea, UiWidget};
use plurimus_test::{click, move_to, press_key, release_at, send_focus, send_press_at, set_focus};
use plurimus_ui::bevy_picking::Pickable;
use plurimus_ui::bevy_picking::events::{PointerCancel, PointerClick, PointerPress};
use plurimus_ui::{Activate, Hovered, InteractionDisabled, ModalOpen, Pressed};
use plurimus_widgets::WidgetsPlugin;
use plurimus_widgets::ratatui_widgets::paragraph::Paragraph;

#[derive(Resource, Default)]
struct Activations(Vec<Entity>);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, BuiPlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(20, 6));
    app.init_resource::<Activations>();
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn count_activations(app: &mut App, entity: Entity) {
    app.world_mut()
        .entity_mut(entity)
        .observe(|on: On<Activate>, mut log: ResMut<Activations>| {
            log.0.push(on.entity);
        });
}

fn activations(app: &App) -> &[Entity] {
    &app.world().resource::<Activations>().0
}

fn full_screen() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        ..Node::default()
    }
}

/// A one-row button at the top-left of `parent`, hoverable and a tab stop.
fn button(app: &mut App, parent: Entity) -> Entity {
    let button = app
        .world_mut()
        .spawn((
            Node {
                width: Val::Px(8.0),
                height: Val::Px(1.0),
                ..Node::default()
            },
            Button,
            TabIndex(0),
            Hovered::default(),
            ChildOf(parent),
        ))
        .id();
    count_activations(app, button);
    button
}

fn settle(app: &mut App) {
    app.update();
    app.update();
}

#[test]
fn a_node_button_activates_by_click_and_enter() {
    let mut app = app();
    let root = app
        .world_mut()
        .spawn(Node {
            padding: UiRect::all(Val::Px(1.0)),
            ..full_screen()
        })
        .id();
    let button = button(&mut app, root);
    settle(&mut app);

    move_to(&mut app, 2, 1);
    assert_eq!(app.world().get::<Hovered>(button), Some(&Hovered(true)));

    send_press_at(&mut app, 2, 1);
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        Some(button),
        "a press focuses the node"
    );
    release_at(&mut app, 2, 1);
    assert_eq!(activations(&app), [button]);

    set_focus(&mut app, button);
    press_key(&mut app, Key::Enter);
    assert_eq!(activations(&app), [button, button]);
}

#[test]
fn a_plurimus_widget_over_a_node_takes_the_click() {
    let mut app = app();
    let root = app.world_mut().spawn(full_screen()).id();
    let node = button(&mut app, root);
    let widget = app
        .world_mut()
        .spawn((
            plurimus_widgets::button("over"),
            UiArea::Fixed(Rect::new(0, 0, 20, 3)),
        ))
        .id();
    count_activations(&mut app, widget);
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), [widget]);
    assert_eq!(
        app.world().get::<Hovered>(node),
        Some(&Hovered(false)),
        "the node beneath is never hovered"
    );
}

#[test]
fn an_open_plurimus_overlay_blocks_node_hits() {
    let mut app = app();
    let root = app.world_mut().spawn(full_screen()).id();
    button(&mut app, root);
    app.world_mut().spawn((
        ModalOpen,
        UiWidget::default(),
        UiArea::Fixed(Rect::new(12, 4, 8, 2)),
    ));
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), &[] as &[Entity]);
}

/// An overlay built of nodes, as a form is, over a page of nodes: a press
/// on it reaches its own buttons and none it is drawn over.
#[test]
fn a_press_inside_an_open_overlay_reaches_only_its_own_nodes() {
    let mut app = app();
    let page = app
        .world_mut()
        .spawn(Node {
            padding: UiRect::top(Val::Px(2.0)),
            ..full_screen()
        })
        .id();
    let beneath = button(&mut app, page);
    let overlay = app
        .world_mut()
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(20.0),
                height: Val::Px(6.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
            ModalOpen,
            UiWidget::default(),
            UiArea::Fixed(Rect::new(0, 0, 20, 6)),
        ))
        .id();
    let own = button(&mut app, overlay);
    settle(&mut app);

    click(&mut app, 2, 0);
    click(&mut app, 2, 2);

    assert_eq!(activations(&app), &[own], "beneath {beneath:?} is covered");
}

/// A root spawned after an open overlay stacks above it on `bevy_ui`'s own
/// order, as a toast or a status bar would; inside the overlay's rect it is
/// still covered.
#[test]
fn a_node_stacked_above_an_open_overlay_is_covered_inside_it() {
    let mut app = app();
    app.world_mut().spawn((
        full_screen(),
        ModalOpen,
        UiWidget::default(),
        UiArea::Fixed(Rect::new(0, 0, 20, 6)),
    ));
    let toast = app
        .world_mut()
        .spawn(Node {
            position_type: PositionType::Absolute,
            ..full_screen()
        })
        .id();
    let above = button(&mut app, toast);
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), &[] as &[Entity], "{above:?} is outside");
}

/// A press on nothing inside a dialog reaches nothing, the window included,
/// so focus stays where the dialog put it.
#[test]
fn a_press_on_an_empty_cell_inside_an_open_overlay_keeps_focus() {
    let mut app = app();
    let overlay = app
        .world_mut()
        .spawn((
            ModalOpen,
            UiWidget::default(),
            UiArea::Fixed(Rect::new(0, 0, 10, 3)),
        ))
        .id();
    let field = app.world_mut().spawn((TabIndex(0), ChildOf(overlay))).id();
    settle(&mut app);
    set_focus(&mut app, field);

    click(&mut app, 2, 1);

    assert_eq!(app.world().resource::<InputFocus>().get(), Some(field));
}

#[test]
fn a_pickable_ignore_node_falls_through() {
    let mut app = app();
    let root = app.world_mut().spawn(full_screen()).id();
    let node = button(&mut app, root);
    app.world_mut().spawn((
        Node {
            position_type: PositionType::Absolute,
            ..full_screen()
        },
        Pickable::IGNORE,
        ChildOf(root),
    ));
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), [node]);
}

#[test]
fn content_rect_excludes_border_and_padding() {
    let mut app = app();
    let node = app
        .world_mut()
        .spawn(Node {
            width: Val::Px(10.0),
            height: Val::Px(5.0),
            border: UiRect::all(Val::Px(1.0)),
            padding: UiRect::all(Val::Px(1.0)),
            ..Node::default()
        })
        .id();
    settle(&mut app);

    let rects = *app
        .world()
        .get::<plurimus_bui::ComputedNodeRect>(node)
        .unwrap();
    assert_eq!(rects.rect, Rect::new(0, 0, 10, 5));
    assert_eq!(rects.content, Rect::new(2, 2, 6, 1));
}

// A disabled node still blocks what is beneath it, as on desktop: the
// press reaches it and stops there.
#[test]
fn a_disabled_node_absorbs_the_press() {
    let mut app = app();
    let root = app.world_mut().spawn((full_screen(), Button)).id();
    count_activations(&mut app, root);
    let cover = button(&mut app, root);
    app.world_mut()
        .entity_mut(cover)
        .insert(InteractionDisabled);
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), &[] as &[Entity]);
}

// Window picking stays on: a press on no node is a press on the window,
// which clears focus as it does on a desktop.
#[test]
fn a_press_on_no_node_clears_focus() {
    let mut app = app();
    let root = app
        .world_mut()
        .spawn(Node {
            width: Val::Px(8.0),
            height: Val::Px(1.0),
            ..Node::default()
        })
        .id();
    let node = button(&mut app, root);
    settle(&mut app);
    set_focus(&mut app, node);

    click(&mut app, 15, 4);

    assert_eq!(app.world().resource::<InputFocus>().get(), None);
}

fn widget_button(app: &mut App) -> Entity {
    let widget = app
        .world_mut()
        .spawn((
            plurimus_widgets::button("under"),
            UiArea::Fixed(Rect::new(0, 0, 20, 3)),
        ))
        .id();
    count_activations(app, widget);
    widget
}

#[test]
fn a_node_over_a_widget_takes_the_press_and_the_hover() {
    let mut app = app();
    let widget = widget_button(&mut app);
    let root = app.world_mut().spawn(full_screen()).id();
    let node = button(&mut app, root);
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), [node]);
    assert_eq!(app.world().get::<Hovered>(node), Some(&Hovered(true)));
    assert_eq!(
        app.world().get::<Hovered>(widget),
        Some(&Hovered(false)),
        "the widget beneath is not hovered"
    );
}

#[test]
fn a_pickable_ignore_node_over_a_widget_lets_the_press_through() {
    let mut app = app();
    let widget = widget_button(&mut app);
    app.world_mut().spawn((full_screen(), Pickable::IGNORE));
    settle(&mut app);

    click(&mut app, 2, 0);

    assert_eq!(activations(&app), [widget]);
}

/// A widget on a node, as a cell widget placed by layout is, with a label
/// drawn over it by a child node.
fn labelled_widget(app: &mut App) -> (Entity, Entity) {
    let widget = app
        .world_mut()
        .spawn((
            Node {
                width: Val::Px(10.0),
                height: Val::Px(2.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
            UiWidget::new(Paragraph::new("")),
            UiArea::Fixed(Rect::new(0, 0, 10, 2)),
            Hovered::default(),
            TabIndex(0),
        ))
        .id();
    let label = app
        .world_mut()
        .spawn((Text::new("label"), ChildOf(widget)))
        .id();
    (widget, label)
}

#[test]
fn a_press_on_a_text_child_of_a_widget_presses_and_focuses_the_widget() {
    let mut app = app();
    let (widget, _) = labelled_widget(&mut app);
    settle(&mut app);

    send_press_at(&mut app, 2, 0);

    assert!(app.world().entity(widget).contains::<Pressed>());
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(widget));
    release_at(&mut app, 2, 0);
    assert!(!app.world().entity(widget).contains::<Pressed>());
}

#[derive(Resource, Default)]
struct HitAt(Option<Vec3>);

#[test]
fn a_widget_on_a_node_is_hit_as_the_widget_above_its_own_node() {
    let mut app = app();
    app.init_resource::<HitAt>();
    let (widget, _) = labelled_widget(&mut app);
    app.world_mut()
        .entity_mut(widget)
        .observe(|press: On<PointerPress>, mut at: ResMut<HitAt>| at.0 = press.hit.position);
    settle(&mut app);

    send_press_at(&mut app, 7, 1);

    assert_eq!(
        app.world().resource::<HitAt>().0,
        Some(Vec3::new(7.0, 1.0, 0.0)),
        "the widget's hit is in cells; its node's is normalized"
    );
}

#[derive(Resource, Default)]
struct Clicks(Vec<Entity>);

fn count_clicks(app: &mut App, entity: Entity) {
    app.init_resource::<Clicks>();
    app.world_mut()
        .entity_mut(entity)
        .observe(|click: On<PointerClick>, mut log: ResMut<Clicks>| log.0.push(click.entity));
}

/// A press, a frame with no input, then the release: the timing a person
/// makes, where the capture has reached bevy's hover map before the release.
fn slow_click(app: &mut App, x: u16, y: u16) {
    send_press_at(app, x, y);
    app.update();
    release_at(app, x, y);
}

#[test]
fn a_slow_click_through_a_label_clicks_the_widget_and_releases_it() {
    let mut app = app();
    let (widget, _) = labelled_widget(&mut app);
    count_clicks(&mut app, widget);
    settle(&mut app);

    slow_click(&mut app, 2, 0);

    assert_eq!(app.world().resource::<Clicks>().0, [widget]);
    assert!(!app.world().entity(widget).contains::<Pressed>());
}

#[test]
fn a_slow_click_on_a_node_inside_a_frame_that_is_no_pick_still_clicks_the_node() {
    let mut app = app();
    let frame = app
        .world_mut()
        .spawn((
            full_screen(),
            UiWidget::new(Paragraph::new("")),
            UiArea::Fill,
        ))
        .id();
    let node = app
        .world_mut()
        .spawn((
            Node {
                width: Val::Px(8.0),
                height: Val::Px(1.0),
                ..Node::default()
            },
            ChildOf(frame),
        ))
        .id();
    count_clicks(&mut app, node);
    settle(&mut app);

    send_press_at(&mut app, 2, 0);
    app.update();
    assert!(
        !app.world().entity(frame).contains::<Pressed>(),
        "the frame takes no press made inside it"
    );
    release_at(&mut app, 2, 0);

    assert_eq!(app.world().resource::<Clicks>().0, [node]);
}

#[derive(Resource, Default)]
struct Cancels(Vec<Entity>);

fn count_cancels(app: &mut App, entity: Entity) {
    app.init_resource::<Cancels>();
    app.world_mut()
        .entity_mut(entity)
        .observe(|cancel: On<PointerCancel>, mut log: ResMut<Cancels>| log.0.push(cancel.entity));
}

#[test]
fn losing_focus_cancels_a_press_made_through_a_label() {
    let mut app = app();
    let (widget, _) = labelled_widget(&mut app);
    count_cancels(&mut app, widget);
    settle(&mut app);
    send_press_at(&mut app, 2, 0);
    app.update();
    assert!(app.world().entity(widget).contains::<Pressed>());

    send_focus(&mut app, false);
    app.update();

    assert!(!app.world().entity(widget).contains::<Pressed>());
    assert_eq!(app.world().resource::<Cancels>().0, [widget]);
}

/// A second widget beside the labelled one, to press once the first gesture
/// is over.
fn neighbour(app: &mut App) -> Entity {
    app.world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("")),
            UiArea::Fixed(Rect::new(12, 0, 4, 2)),
            Hovered::default(),
        ))
        .id()
}

#[test]
fn a_label_despawned_under_its_press_ends_the_press_on_release() {
    let mut app = app();
    let (widget, label) = labelled_widget(&mut app);
    let other = neighbour(&mut app);
    settle(&mut app);
    send_press_at(&mut app, 2, 0);
    app.world_mut().entity_mut(label).despawn();
    app.update();

    release_at(&mut app, 2, 0);
    app.update();
    assert!(!app.world().entity(widget).contains::<Pressed>());

    send_press_at(&mut app, 13, 0);
    assert!(app.world().entity(other).contains::<Pressed>());
}

#[test]
fn a_label_despawned_under_its_press_ends_the_press_on_focus_loss() {
    let mut app = app();
    let (widget, label) = labelled_widget(&mut app);
    count_cancels(&mut app, widget);
    settle(&mut app);
    send_press_at(&mut app, 2, 0);
    app.world_mut().entity_mut(label).despawn();
    app.update();

    send_focus(&mut app, false);
    app.update();

    assert!(!app.world().entity(widget).contains::<Pressed>());
    assert_eq!(app.world().resource::<Cancels>().0, [widget]);
}
