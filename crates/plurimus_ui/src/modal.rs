//! Generic modal-overlay primitives the picking backend enforces.
//!
//! A modal overlay (a dialog, a palette) carries [`ModalOpen`] while it
//! is showing, and the root's screen rect is the geometry a press and a
//! wheel tick are both hit-tested against. A pointer outside every open
//! modal reaches only the barrier, whose press or tick dismisses them; a
//! pointer inside one is confined to the subtrees of the modals containing
//! it, so nothing an overlay covers is reachable through it. A press on a
//! [`ModalityToggle`] entity outside the overlays dismisses only the modals
//! it does not own, then lands. Every dismissal carries its
//! [`DismissCause`], so an owner can close on a press yet survive a tick.

use core::iter;

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, Commands, Component, EntityEvent, Query, With};
use bevy_ecs::system::SystemParam;
use plurimus_core::ratatui_core::layout::Position;

use crate::interaction::ComputedWidgetArea;

/// Present on a modal overlay root while it is showing. The root's
/// [`ComputedWidgetArea`] is the geometry that confines input: a pointer
/// inside it reaches this modal's subtree and nothing else, and one outside
/// every open modal dismisses. Its owner removes the component when the
/// modal closes.
#[derive(Component, Debug, Clone, Copy)]
pub struct ModalOpen;

/// Marks an entity whose activation changes modal state: a press on one
/// outside every open modal reaches it instead of the barrier, dismissing
/// only the modals it does not own - those whose [`ModalOpen`] root descends
/// from it - which is how an opener closes what it opened and a
/// neighbouring opener switches to its own.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ModalityToggle;

/// Asks the owner of an open modal to close it (and restore focus); the
/// owner decides, by its [`DismissCause`], whether it does.
#[derive(EntityEvent, Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ModalDismiss {
    /// The open modal root to dismiss.
    pub entity: Entity,
    /// What sent the dismissal.
    pub cause: DismissCause,
}

impl ModalDismiss {
    /// A dismissal of the modal rooted at `entity`, sent by `cause`.
    #[must_use]
    pub const fn new(entity: Entity, cause: DismissCause) -> Self {
        Self { entity, cause }
    }
}

/// What sent a [`ModalDismiss`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DismissCause {
    /// A press outside every open modal.
    Press,
    /// A wheel tick outside every open modal.
    Wheel,
    /// A press on a [`ModalityToggle`] that does not own the modal.
    Toggle,
    /// The app or a widget asked, such as a close key.
    Requested,
}

/// The open-modal state the picking backend and the wheel router consult.
#[derive(SystemParam)]
pub(crate) struct ModalGuard<'w, 's> {
    open: Query<'w, 's, (Entity, &'static ComputedWidgetArea), With<ModalOpen>>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl ModalGuard<'_, '_> {
    /// Whether a pointer at `position` may reach `entity`: everything,
    /// where no overlay covers the position, else the subtrees of the
    /// overlays that do. Taking their union is what admits a submenu
    /// inside its parent, and needs no ordering among open modals.
    pub(crate) fn admits(&self, position: Position, entity: Entity) -> bool {
        !self.confines(position)
            || iter::once(entity)
                .chain(self.parents.iter_ancestors(entity))
                .any(|ancestor| self.contains(position, ancestor))
    }

    /// Whether a pointer at `position` closes what is open: there is an
    /// open modal, and none of them covers the position.
    pub(crate) fn dismisses(&self, position: Position) -> bool {
        self.is_open() && !self.confines(position)
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.open.is_empty()
    }

    pub(crate) fn dismiss_all(&self, cause: DismissCause, commands: &mut Commands) {
        for (root, _) in self.open.iter() {
            commands.trigger(ModalDismiss::new(root, cause));
        }
    }

    /// Dismisses the open modals `toggle` does not own, returning whether
    /// there were any.
    pub(crate) fn dismiss_unowned(&self, toggle: Entity, commands: &mut Commands) -> bool {
        let mut dismissed = false;
        for (root, _) in self.open.iter() {
            if !self
                .parents
                .iter_ancestors(root)
                .any(|owner| owner == toggle)
            {
                commands.trigger(ModalDismiss::new(root, DismissCause::Toggle));
                dismissed = true;
            }
        }
        dismissed
    }

    fn confines(&self, position: Position) -> bool {
        self.open.iter().any(|(_, area)| area.0.contains(position))
    }

    fn contains(&self, position: Position, entity: Entity) -> bool {
        self.open
            .get(entity)
            .is_ok_and(|(_, area)| area.0.contains(position))
    }
}
