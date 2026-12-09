//! The Quantum Crafter and its terminal (slice 6): block, host, menus, screens and the terminal part, wired here.

use crate::api::storage::key_of_stack;
use crate::api::Pos;
use mod_api::{Host, ItemStack, Registrar, RegistrationContext, ServerHost};

pub(crate) mod block;
pub(crate) mod host;
pub(crate) mod logic;
pub(crate) mod menu;
pub(crate) mod screen;
pub(crate) mod terminal;
pub(crate) mod terminal_screen;
pub(crate) mod wire;

/// The terminal's view of the crafters, over `host`.
struct Crafters;

static CRAFTERS: Crafters = Crafters;

impl terminal::CrafterSource for Crafters {
    fn crafters(&self, host: &dyn Host) -> Vec<Pos> {
        host::positions(host)
    }

    fn state(&self, host: &dyn Host, pos: Pos) -> Option<terminal::CrafterState> {
        let crafter = host::crafter_at(host, pos)?;
        let view = host::view(host, &crafter)?;
        let slots = view
            .patterns
            .iter()
            .enumerate()
            .map(|(i, pattern)| terminal::Slot { pattern: pattern.as_ref().map(|stack| key_of_stack(host, stack)), enabled: view.enabled[i], invalid: view.invalid[i] })
            .collect();
        Some(terminal::CrafterState { name: view.name, shown: view.show, slots })
    }

    fn pattern(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize) -> Option<ItemStack> {
        let crafter = host::crafter_at(&*host, pos)?;
        host::view(&*host, &crafter)?.patterns.into_iter().nth(slot).flatten()
    }

    fn set_pattern(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize, stack: Option<ItemStack>) -> bool {
        host::crafter_at(&*host, pos).is_some_and(|crafter| host::set_pattern(host, &crafter, slot, stack))
    }

    fn toggle(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize) -> bool {
        let Some(crafter) = host::crafter_at(&*host, pos) else { return false };
        let done = host::toggle(host, &crafter, slot);
        if done {
            block::wake(host.dimension(), pos);
        }
        done
    }

    fn open_config(&self, host: &mut dyn ServerHost, player: u128, pos: Pos, slot: usize, anchor: Pos) -> bool {
        host::crafter_at(&*host, pos).is_some_and(|crafter| menu::open_pattern_config(host, player, &crafter, slot, anchor, menu::Back::Terminal(back_to_terminal)))
    }
}

fn back_to_terminal(host: &mut dyn ServerHost, player: u128) {
    terminal::reopen(host, player);
}

pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    block::register(r);
    menu::register(r);
    screen::register(r, cx);
    terminal::register(r, cx, &CRAFTERS);
}

pub(crate) fn forget_all() {
    block::forget();
    host::forget();
    menu::forget();
    terminal::forget_all();
}

pub(crate) fn client_forget() {
    screen::client_forget();
    terminal_screen::client_forget();
}

pub(crate) fn player_logout(player: u128) {
    menu::player_logout(player);
    terminal::player_logout(player);
}
