//! Click helpers for a block with a menu: sneaking, opening the menu, the result a handled click answers.

use mod_api::{BlockClick, InteractionResult, ServerHost};

/// Whether the player is sneaking (secondary use).
pub(crate) fn sneaking(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

/// Opens the menu of the block entity at the click for the clicking player.
pub(crate) fn open_menu(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let (Some(player), Some(entity)) = (host.player(click.player), host.block_entity(level, click.pos)) else { return false };
    matches!(player.open_menu(host, entity), Ok(true))
}

/// What a click answers: handled on the server, or passed on.
pub(crate) fn handled(done: bool) -> InteractionResult {
    if done { InteractionResult::SuccessServer } else { InteractionResult::Pass }
}
