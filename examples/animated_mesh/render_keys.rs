use bevy_app::{App, AppExit, Update};
use bevy_ecs::prelude::{Commands, Entity, MessageReader, MessageWriter, Query};
use plurimus::render3d::{EdgeOverlay, EdgeSource, LuminanceRamp, RAMP_SHADING, Strategy3d};
use plurimus::term::HeldModifiers;
use plurimus::term::bevy_input::ButtonState;
use plurimus::term::bevy_input::keyboard::{Key, KeyboardInput};

/// Upstream's daylit scene sits high in linear space, where the ramp's
/// default boost for dark scenes would saturate every cell.
pub const LUMINANCE_SCALE: f32 = 0.8;

/// Measured on the fox from the starting orbit: the overlay's default draws a
/// few cells of it, and a quarter of that outlines the fox and the horizon
/// without the ground's own slope.
pub const DEPTH_THRESHOLD: f32 = 0.0005;

pub fn add_render_keys(app: &mut App) {
    app.add_systems(Update, (quit_on_key, handle_render_keys));
}

fn quit_on_key(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    mut exit: MessageWriter<AppExit>,
) {
    for key in keys.read() {
        let ctrl_c = held.get().ctrl && key.logical_key == Key::Character("c".into());
        if key.state == ButtonState::Pressed
            && (key.logical_key == Key::Character("q".into()) || ctrl_c)
        {
            exit.write(AppExit::Success);
        }
    }
}

fn handle_render_keys(
    mut keys: MessageReader<KeyboardInput>,
    mut cameras: Query<(Entity, &mut Strategy3d, Option<&EdgeOverlay>)>,
    mut commands: Commands,
) {
    for key in keys.read() {
        if key.state == ButtonState::Released {
            continue;
        }
        if key.logical_key == Key::Character("t".into()) {
            for (_, mut strategy, _) in &mut cameras {
                *strategy = next_strategy(*strategy);
            }
        } else if key.logical_key == Key::Character("e".into()) {
            cycle_edges(&cameras, &mut commands);
        }
    }
}

fn cycle_edges(
    cameras: &Query<(Entity, &mut Strategy3d, Option<&EdgeOverlay>)>,
    commands: &mut Commands,
) {
    for (camera, _, overlay) in cameras {
        match next_edge_source(overlay.map(|overlay| overlay.source)) {
            Some(source) => {
                let mut overlay = EdgeOverlay::default().with_source(source);
                overlay.depth_threshold = DEPTH_THRESHOLD;
                commands.entity(camera).insert(overlay);
            }
            None => {
                commands.entity(camera).remove::<EdgeOverlay>();
            }
        }
    }
}

const fn next_edge_source(source: Option<EdgeSource>) -> Option<EdgeSource> {
    match source {
        None => Some(EdgeSource::Luminance),
        Some(EdgeSource::Luminance) => Some(EdgeSource::Depth),
        Some(EdgeSource::Depth) => Some(EdgeSource::Both),
        Some(_) => None,
    }
}

fn next_strategy(strategy: Strategy3d) -> Strategy3d {
    match strategy {
        Strategy3d::Halfblocks => {
            Strategy3d::Luminance(LuminanceRamp::new(RAMP_SHADING).with_scale(LUMINANCE_SCALE))
        }
        Strategy3d::Luminance(ramp) if ramp.characters == RAMP_SHADING => {
            Strategy3d::Luminance(LuminanceRamp::default().with_scale(LUMINANCE_SCALE))
        }
        Strategy3d::Luminance(_) => Strategy3d::Braille,
        _ => Strategy3d::Halfblocks,
    }
}
