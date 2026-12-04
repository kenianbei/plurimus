//! Every stock pipeline places its systems in the terminal render schedule
//! without an edge bevy would report as redundant, so an app's own schedule
//! warnings are not buried under the workspace's.

#![cfg(all(feature = "widgets", feature = "bevy-ui", feature = "2d"))]

use bevy_app::App;
use bevy_ecs::schedule::{LogLevel, ScheduleBuildSettings};
use plurimus::bui::BuiPlugin;
use plurimus::core::{CorePlugin, TerminalRender, TerminalRenderApp, TerminalSize};
use plurimus::render2d::Plugin2d;
use plurimus::widgets::WidgetsPlugin;

#[test]
fn the_terminal_render_hierarchy_has_no_redundant_edge() {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin, BuiPlugin, Plugin2d));
    app.insert_resource(TerminalSize::new(20, 6));
    app.sub_app_mut(TerminalRenderApp)
        .edit_schedule(TerminalRender, |schedule| {
            schedule.set_build_settings(ScheduleBuildSettings {
                hierarchy_detection: LogLevel::Error,
                ..ScheduleBuildSettings::default()
            });
        });

    app.update();
}
