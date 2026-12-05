//! The border set a stock bordered widget draws.

use bevy_ecs::prelude::Component;
use plurimus_core::ratatui_core::symbols::border;

/// The border a [`Pane`](crate::Pane) or a menu popup draws, any ratatui
/// [`border::Set`] - a named one such as [`border::ROUNDED`], one from
/// `BorderType::to_border_set`, or an app's own; either draws
/// [`border::PLAIN`] without one. A border is one cell thick, so a set of
/// double-width glyphs is not supported.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetBorder(pub border::Set<'static>);
