//! The Stock Export, Import Export and Advanced IO buses (slice 6).

use mod_api::Registrar;

pub(crate) mod logic;
pub(crate) mod screen;

pub(crate) fn register(r: &mut dyn Registrar) {
    logic::register(r);
    screen::register();
}

pub(crate) fn client_forget() {
    screen::client_forget();
}
