//! Generic machinery for a container drawn from row children.
//!
//! Two widgets are built this way - the list box and the table - and both
//! need the same things a container cannot work out for itself: how tall its
//! content is, whether a row changed, and what to draw beside the row under
//! the cursor. Rows are children, and a child's change never marks its
//! parent, so no query filter on the container can see one.
//!
//! Every system here runs in [`WidgetSystems::Layout`](crate::WidgetSystems),
//! before the stylists read what they leave behind.

use std::marker::PhantomData;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{Changed, Commands, Component, Or, Query, RemovedComponents, With};
use bevy_ecs::query::QueryFilter;
use plurimus_core::ratatui_core::layout::Size;
use plurimus_core::ratatui_core::text::{Line, Text};

use plurimus_core::ratatui_core::style::Style;
use plurimus_ui::{ComputedWidgetArea, ScrollArea, StylistCache, UiTheme};

/// Marks a container whose content changed: a row added, edited, restyled,
/// or selected.
///
/// [`mark_dirty_content`] and [`mark_cleared`] set it, and the container's
/// stylist reads it beside its `StylistCache` rather than hashing every row
/// to find out whether it need redraw.
#[derive(Component)]
pub(crate) struct ContentDirty<M: Send + Sync + 'static>(PhantomData<M>);

impl<M: Send + Sync + 'static> Default for ContentDirty<M> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

// Upstream's list cursor, shared with the table so both containers are
// driven and drawn by one rule; the passes below keep it live and visible.
pub(crate) use plurimus_ui::bevy_ui_widgets::ActiveDescendant;

/// Points `container`'s cursor at `row`. The cursor is immutable, so it is
/// inserted, and only when it moves: an unchanged insert would still count
/// as a change and reveal the row again.
pub(crate) fn point_cursor(
    container: Entity,
    active: &ActiveDescendant,
    row: Entity,
    commands: &mut Commands,
) {
    if active.0 != Some(row) {
        commands
            .entity(container)
            .insert(ActiveDescendant(Some(row)));
    }
}

/// Lights a row's marker gutter without claiming it is selected.
///
/// [`Selected`](plurimus_ui::Selected) is a list's selection channel,
/// written by [`listbox_update_selection`](crate::listbox_update_selection)
/// and read as "the user picked this" - [`Checked`](plurimus_ui::Checked) a
/// table's. A row can also be marked for a reason of the app's own -
/// a command already in force, a file with unsaved edits - and saying that
/// with the selection channel means any app-wide selection updater
/// silently redefines it. Nothing in this crate ever writes this one.
///
/// Drawn by [`ListBoxSelectionMarker`](crate::ListBoxSelectionMarker),
/// which lights the gutter for a row that is selected, marked, or both.
#[derive(Component, Debug, Clone, Copy)]
pub struct Marked;

/// Trailing content the list right-aligns against its own drawn width - a
/// shortcut hint beside a command name, a count beside a group.
///
/// The width a row is drawn at exists only inside the list, after placement
/// and after any scrollbar gutter, so a row built by an app can never hold
/// the number to align against. Only the row's first line carries it; a
/// list too narrow for both keeps one space between them and lets the text
/// truncate.
#[derive(Component, Debug, Clone)]
pub struct ListItemTrailing(pub Line<'static>);

/// Draws a [`ListItem`](crate::ListItem) as more than one terminal row, in place of its
/// [`UiLabel`](plurimus_ui::UiLabel).
///
/// Explicit line breaks only: the list truncates a line rather than
/// wrapping it, so a row is exactly as tall as the [`Text`] has lines. An
/// empty one still takes a row. Only the list box reads this - every other
/// widget draws the single-line label, which stays the row's label for
/// anything that asks.
#[derive(Component, Debug, Clone)]
pub struct ListItemText(pub Text<'static>);

// A row is at least one line tall, so an empty `ListItemText` cannot make
// two rows share a top and swallow the clicks meant for one of them.
pub(crate) fn row_height(text: Option<&ListItemText>) -> u16 {
    text.map_or(1, |text| {
        u16::try_from(text.0.height()).unwrap_or(u16::MAX).max(1)
    })
}

/// Forwards a row's change to the container that draws it.
///
/// `RowsChanged` says what counts as a row edit and `SelfChanged` what
/// counts as a change to the container itself, beside its rows coming and
/// going, which is watched here; the markers `Container` and `Row` are
/// matched here too, so neither filter carries its own `With`.
pub(crate) fn mark_dirty_content<Container, Row, RowsChanged, SelfChanged>(
    rows: Query<&ChildOf, (With<Row>, RowsChanged)>,
    changed: Query<Entity, (With<Container>, Or<(Changed<Children>, SelfChanged)>)>,
    // Losing the last child removes `Children` outright, which `Changed`
    // never reports.
    mut emptied: RemovedComponents<Children>,
    mut content: Query<&mut ContentDirty<Container>>,
) where
    Container: Component,
    Row: Component,
    RowsChanged: QueryFilter + 'static,
    SelfChanged: QueryFilter + 'static,
{
    let touched = rows
        .iter()
        .map(ChildOf::parent)
        .chain(changed.iter())
        .chain(emptied.read());
    for container in touched {
        if let Ok(mut dirty) = content.get_mut(container) {
            dirty.set_changed();
        }
    }
}

/// Forwards a row losing `C` to the container that draws it.
///
/// `Changed` never fires for a component that goes, and the row keeps no
/// record that it had one, so each component a container draws from its
/// rows is registered once for that container, beside the `Changed` filter
/// it completes.
pub(crate) fn mark_cleared<Container: Component, C: Component>(
    mut removed: RemovedComponents<C>,
    parents: Query<&ChildOf>,
    mut content: Query<&mut ContentDirty<Container>>,
) {
    // A despawned row resolves to nothing, which is right: its container
    // hears about it through its own `Children` instead.
    for row in removed.read() {
        if let Ok(mut dirty) = parents
            .get(row)
            .and_then(|parent| content.get_mut(parent.parent()))
        {
            dirty.set_changed();
        }
    }
}

/// Keeps a container's [`ActiveDescendant`] pointing at a live row.
///
/// A row it named can be despawned or reparented - filtering a list is
/// despawning its children and spawning new ones - and nothing about the
/// container says so afterwards, leaving a cursor that highlights nothing
/// and moves from nowhere. The first surviving row is where a container
/// with no cursor already sends its first key press, so it is where a lost
/// one lands.
///
/// A cursor an app deliberately emptied stays empty: only a value naming a
/// row that is gone is repaired.
pub(crate) fn repair_active_descendants<Container, Row>(
    containers: Query<(Option<&Children>, &ActiveDescendant), With<Container>>,
    refilled: Query<Entity, (With<Container>, Changed<Children>)>,
    // Losing the last child removes `Children` outright, so the container
    // an emptied list leaves behind matches no `Changed<Children>` filter.
    mut emptied: RemovedComponents<Children>,
    rows: Query<(), Row>,
    mut commands: Commands,
) where
    Container: Component,
    Row: QueryFilter + 'static,
{
    for container in refilled.iter().chain(emptied.read()) {
        let Ok((children, active)) = containers.get(container) else {
            continue;
        };
        let Some(current) = active.0 else {
            continue;
        };
        let kept = children.is_some_and(|kept| kept.contains(&current)) && rows.contains(current);
        if kept {
            continue;
        }
        let first =
            children.and_then(|kept| kept.iter().copied().find(|&child| rows.contains(child)));
        commands.entity(container).insert(ActiveDescendant(first));
    }
}

/// Keeps a scrollable container's content size at (content width, summed
/// row heights), so the generic scroll machinery windows it correctly.
///
/// A scroll area windows a widget whole, so the content is as tall as every
/// row the container draws - which is why a scrolled table's header band
/// scrolls with its body.
///
/// Only a list box's rows can be taller than one line, through
/// [`ListItemText`], so the height query is inert for a table: its rows
/// read `None` and its extent can only move when a row is added or removed.
/// The [`ContentDirty`] term reports a row's edit and, for both containers,
/// the last row going, which takes `Children` with it.
pub(crate) fn sync_row_scroll<Container: Component, Row: Component>(
    mut containers: Query<
        (&ComputedWidgetArea, Option<&Children>, &mut ScrollArea),
        (
            With<Container>,
            Or<(
                Changed<Children>,
                Changed<ComputedWidgetArea>,
                Changed<ScrollArea>,
                Changed<ContentDirty<Container>>,
            )>,
        ),
    >,
    rows: Query<Option<&ListItemText>, With<Row>>,
) {
    for (area, children, mut scroll) in &mut containers {
        let lines: u16 = children
            .into_iter()
            .flatten()
            .filter_map(|&child| rows.get(child).ok())
            .map(row_height)
            .fold(0, u16::saturating_add);
        let content = Size::new(scroll.content_width(area.0.width), lines);
        if scroll.content_size != content {
            scroll.content_size = content;
        }
    }
}

/// Shared, so the crate's cursor cannot differ between two containers.
pub(crate) const CURSOR_SYMBOL: &str = "> ";

/// The style a container's cursor row resolves to.
///
/// Shared for the same reason [`cursor_symbol`] is: a container driven
/// through [`ActiveDescendant`] while focus sits on whatever is doing the
/// driving is still the thing being operated, and that must not be true of
/// one container and false of the other. Without it the row a search field
/// is stepping resolves to the resting style - an invisible cursor, in the
/// case the component exists for.
pub(crate) fn cursor_style(next: StylistCache, driven: bool, theme: &UiTheme) -> Style {
    next.with_focused(next.state().focused || driven)
        .style(theme)
}

/// The cursor a container draws, `over` replacing the default when a
/// widget carries one of its own.
pub(crate) fn cursor_symbol(over: Option<&Line<'static>>) -> Line<'static> {
    over.cloned().unwrap_or_else(|| Line::from(CURSOR_SYMBOL))
}

/// What a container's copy takes, one row per line in child order: in a
/// multi-select container every selected row when any is - a list's
/// [`Selected`](plurimus_ui::Selected), a table's
/// [`Checked`](plurimus_ui::Checked) - and otherwise the rows `fallback`
/// keeps - the cursor's, or a whole column's worth. `rows` names each row
/// beside whether it is selected, and `text` reads the one it is given.
///
/// Single-select is left to the cursor because its one selected row is
/// whatever was last picked, which stays behind as the cursor moves on.
/// [`Marked`] is not selection, so it has no say.
pub(crate) fn copied_text(
    rows: impl Iterator<Item = (Entity, bool)> + Clone,
    is_multi_select: bool,
    fallback: impl Fn(Entity) -> bool,
    text: impl Fn(Entity) -> String,
) -> String {
    let is_checked_set = is_multi_select && rows.clone().any(|(_, checked)| checked);
    rows.filter(|&(row, checked)| {
        if is_checked_set {
            checked
        } else {
            fallback(row)
        }
    })
    .map(|(row, _)| text(row))
    .collect::<Vec<_>>()
    .join("\n")
}
