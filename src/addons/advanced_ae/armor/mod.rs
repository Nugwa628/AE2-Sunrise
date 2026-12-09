//! Quantum Armor (slice 5): item Parts and their tick, card effects, grid cards, screens, hotkeys and the worn model.

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod cards;
pub(crate) mod effects;
pub(crate) mod grid;
pub(crate) mod hotkeys;
pub(crate) mod item;
pub(crate) mod menu;
pub(crate) mod power;
pub(crate) mod render;
pub(crate) mod screen;
pub(crate) mod vanilla_model;
pub(crate) mod wire;

pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    item::register(r);
    effects::register(r);
    hotkeys::register(r, cx);
    render::register(r);
    cards::register(r);
    vanilla_model::register(r);
}

pub(crate) fn forget_all() {
    effects::forget_all();
    hotkeys::forget_all();
}

pub(crate) fn client_forget() {
    effects::client_forget();
    hotkeys::client_forget();
}
