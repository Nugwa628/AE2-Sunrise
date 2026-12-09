//! The Throughput Monitor and its Configurator (slice 6).

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod item;
pub(crate) mod logic;

pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    item::register(r, cx);
}
