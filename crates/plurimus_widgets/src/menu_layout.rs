//! Sizing and row placement for menu popups.
//!
//! A menu popup has to know its size before `popover` can decide where it
//! fits, so the width is measured from the widest item label - by display
//! width, not char count - and the height from the row count, both padded by
//! the frame. Once the popup has a placed rect, each item is given the row
//! inside it that the item's own hit-testing then uses.

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::hierarchy::Children;
use bevy_ecs::prelude::{Mut, Query, With, Without};
use plurimus_core::ratatui_core::layout::{Rect, Size};

use crate::popover::Popover;
use plurimus_core::{UiArea, UiOrder};
use plurimus_ui::ComputedWidgetArea;
use plurimus_ui::UiLabel;
use plurimus_ui::bevy_ui_widgets::{MenuItem, MenuPopup};

const POPUP_FRAME: u16 = 1;
const ITEM_PADDING: u16 = 1;

pub(crate) fn size_menu_popups(
    mut popups: Query<(&mut Popover, Option<&Children>), With<MenuPopup>>,
    items: Query<&UiLabel, With<MenuItem>>,
) {
    for (mut popover, children) in &mut popups {
        let labels = children
            .into_iter()
            .flatten()
            .filter_map(|&child| items.get(child).ok());
        let (rows, widest) = labels.fold((0u16, 0u16), |(rows, widest), label| {
            (rows + 1, widest.max(label.0.width() as u16))
        });
        let size = Size::new(
            widest + 2 * (POPUP_FRAME + ITEM_PADDING),
            rows + 2 * POPUP_FRAME,
        );
        if popover.size != size {
            popover.size = size;
        }
    }
}

// Items carry no camera of their own: they are children of the popup, which
// propagates the camera its anchor gave it, so the hierarchy already says
// where they draw.
pub(crate) fn place_menu_items(
    popups: Query<
        (&UiArea, &ComputedWidgetArea, Option<&UiOrder>, &Children),
        (With<MenuPopup>, Without<MenuItem>),
    >,
    mut items: Query<(&mut UiArea, &mut ComputedWidgetArea, Option<Mut<UiOrder>>), With<MenuItem>>,
) {
    for (popup_area, popup_computed, popup_order, children) in &popups {
        let UiArea::Fixed(local) = *popup_area else {
            continue;
        };
        let above = UiOrder(popup_order.map_or(0, |order| order.0).saturating_add(1));
        let mut index = 0;
        for &child in children {
            let Ok((mut area, mut computed, order)) = items.get_mut(child) else {
                continue;
            };
            area.set_if_neq(UiArea::Fixed(inner_row(local, index)));
            computed.set_if_neq(ComputedWidgetArea(inner_row(popup_computed.0, index)));
            if let Some(mut order) = order {
                order.set_if_neq(above);
            }
            index += 1;
        }
    }
}

fn inner_row(popup: Rect, index: usize) -> Rect {
    Rect::new(
        popup.x.saturating_add(POPUP_FRAME),
        popup
            .y
            .saturating_add(POPUP_FRAME)
            .saturating_add(index as u16),
        popup.width.saturating_sub(2 * POPUP_FRAME),
        1,
    )
    .intersection(popup)
}
