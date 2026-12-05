//! An edge overlay reading depth draws from the camera's `DepthFrame` with
//! nothing else asking for depth: no occlusion and no depth strategy.
//!
//! Runs without a GPU: the readback components are filled by hand, which is
//! what the render stack's readback observers would write.

use bevy_app::App;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_camera::Camera3d;
use bevy_image::Image;
use bevy_math::UVec2;
use bevy_render::storage::ShaderBuffer;
use plurimus_3d::{
    DepthFrame, DepthReadback, EdgeOverlay, EdgeSource, Plugin3d, ReadbackFrame, Strategy3d,
};
use plurimus_core::{CorePlugin, TerminalCamera, TerminalSize};
use plurimus_test::composed_frame;

const COLUMNS: u16 = 10;
const ROWS: u16 = 6;
/// `Strategy3d::None` reads one pixel across and two down per cell.
const FRAME: UVec2 = UVec2::new(COLUMNS as u32, ROWS as u32 * 2);
const GRAY: [u8; 4] = [128, 128, 128, 255];
const FAR: f32 = 0.01;
const NEAR: f32 = 0.5;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, AssetPlugin::default()));
    app.init_asset::<Image>();
    app.init_asset::<ShaderBuffer>();
    app.add_plugins(Plugin3d);
    app.insert_resource(TerminalSize::new(COLUMNS, ROWS));
    app
}

/// A uniformly gray frame, so luminance has no edge to find, with `depth_at`
/// giving each pixel's depth.
fn spawn_camera(app: &mut App, depth_at: impl Fn(u32, u32) -> f32) {
    let mut color = ReadbackFrame::default();
    color.pixels = GRAY.repeat((FRAME.x * FRAME.y) as usize);
    color.size = FRAME;
    let mut depth = DepthFrame::default();
    depth.depths = (0..FRAME.x * FRAME.y)
        .map(|index| depth_at(index % FRAME.x, index / FRAME.x))
        .collect();
    depth.size = FRAME;
    app.world_mut().spawn((
        Camera3d::default(),
        TerminalCamera::default(),
        Strategy3d::None,
        DepthReadback,
        EdgeOverlay::default().with_source(EdgeSource::Depth),
        color,
        depth,
    ));
}

fn drawn_cells(frame: &str) -> usize {
    frame
        .chars()
        .filter(|symbol| !symbol.is_whitespace())
        .count()
}

#[test]
fn a_depth_step_draws_edges_with_no_other_depth_reader() {
    let mut app = app();
    spawn_camera(&mut app, |x, y| {
        let is_near = (3..7).contains(&x) && (4..8).contains(&y);
        if is_near { NEAR } else { FAR }
    });

    app.update();

    let frame = composed_frame(&app);
    assert!(drawn_cells(&frame) > 0, "{frame}");
}

#[test]
fn uniform_depth_draws_no_edges() {
    let mut app = app();
    spawn_camera(&mut app, |_, _| FAR);

    app.update();

    let frame = composed_frame(&app);
    assert_eq!(drawn_cells(&frame), 0, "{frame}");
}
