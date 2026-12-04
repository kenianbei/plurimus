//! Ending a gesture bevy does not end: a cancelled pointer, and a press whose
//! target was despawned under it.

use bevy_ecs::entity::{Entities, Entity};
use bevy_ecs::prelude::{Commands, MessageReader, Query, Res, ResMut, With};
use bevy_picking::backend::HitData;
use bevy_picking::events::{Pointer, PointerCancel};
use bevy_picking::hover::PointerCaptureMap;
use bevy_picking::pointer::{PointerAction, PointerId, PointerInput, PointerLocation};
use bevy_ui::Pressed;
use plurimus_core::ComputedUiCamera;

use crate::interaction::ComputedWidgetArea;
use crate::pointer::PressedWidget;

/// bevy's own cancel reaches nothing: the hover map is emptied for a
/// cancelled pointer before its events run. So a cancel ends the gesture
/// from here, with the event bevy would have sent: to what was captured,
/// the capture being the gesture, or with no capture to every pressed
/// widget, which is how an uncaptured upstream widget's ends.
pub(crate) fn cancel_gestures(
    mut inputs: MessageReader<PointerInput>,
    capture: Res<PointerCaptureMap>,
    pressed: Query<(Entity, &ComputedUiCamera), (With<Pressed>, With<ComputedWidgetArea>)>,
    widget: PressedWidget,
    mut commands: Commands,
) {
    for input in inputs.read() {
        if !matches!(input.action, PointerAction::Cancel) {
            continue;
        }
        let pointer = Pointer::new(input.pointer_id, input.location.clone());
        if let Some((entity, hit)) = capture.get(&input.pointer_id) {
            cancel(entity, &pointer, hit.clone(), &mut commands);
            if let Some(widget) = widget.of(entity) {
                commands.entity(widget).remove::<Pressed>();
            }
            continue;
        }
        for (entity, camera) in &pressed {
            let Some(camera) = camera.0 else {
                continue;
            };
            let hit = HitData::new(camera, 0.0, None, None);
            cancel(entity, &pointer, hit, &mut commands);
            commands.entity(entity).remove::<Pressed>();
        }
    }
}

/// What a press landed on can be despawned under it, a label rebuilt while
/// held. Nothing then reaches its widget, so the gesture is cancelled.
pub(crate) fn cancel_orphaned_press(
    mut capture: ResMut<PointerCaptureMap>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    pressed: Query<Entity, (With<Pressed>, With<ComputedWidgetArea>)>,
    entities: &Entities,
    mut commands: Commands,
) {
    let mouse = PointerId::Mouse;
    if capture
        .get(&mouse)
        .is_none_or(|(captured, _)| entities.contains(captured))
    {
        return;
    }
    let Some((_, hit)) = capture.release(mouse) else {
        return;
    };
    let location = pointers
        .iter()
        .find_map(|(id, at)| at.location.clone().filter(|_| *id == mouse));
    for entity in &pressed {
        if let Some(location) = &location {
            let pointer = Pointer::new(mouse, location.clone());
            cancel(entity, &pointer, hit.clone(), &mut commands);
        }
        commands.entity(entity).remove::<Pressed>();
    }
}

fn cancel(entity: Entity, pointer: &Pointer, hit: HitData, commands: &mut Commands) {
    commands.trigger(PointerCancel {
        entity,
        pointer: pointer.clone(),
        hit,
    });
}
