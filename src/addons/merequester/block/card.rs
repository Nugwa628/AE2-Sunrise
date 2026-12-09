//! ME Requester settings on AE2's Memory Card (MemoryCardItem's exportSettings and importSettings): sneak-use saves the
//! request slots on the card, use pastes them without any crafting link.

use crate::addons::merequester::REQUESTER_BLOCK;
use crate::addons::merequester::block::{export_memory_card, import_memory_card, mutate_state, snapshot};
use crate::addons::merequester::ui;
use mod_api::*;

const MEMORY_CARD: &str = "ae2:memory_card";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const SETTINGS: &str = "ae2:settings";
const SETTINGS_FROM: &str = "ae2:settings_from";
const P2P_FREQUENCY: &str = "ae2:p2p_freq";

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let card = r.item_key(MEMORY_CARD);
    r.item_part(card, RequesterCard);
}

struct RequesterCard;

fn custom_data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|c| c.as_nbt().get(&js(CUSTOM_DATA))) {
        Some(Tag::Compound(tag)) => tag.clone(),
        _ => Compound::new(),
    }
}

fn with_custom_data(stack: &ItemStack, data: Compound) -> Option<ItemStack> {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    patch.insert(js(CUSTOM_DATA), Tag::Compound(data));
    let mut out = stack.clone();
    out.set_components(patch).ok()?;
    Some(out)
}

fn sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

fn is_requester_at(host: &dyn Host, pos: [i32; 3]) -> bool {
    host.level(host.dimension())
        .and_then(|level| level.block(host, pos))
        .and_then(|b| b.id(host))
        .is_some_and(|id| id == REQUESTER_BLOCK)
}

/// MemoryCardItem.notifyUser: PlayerMessages' line on the action bar.
fn notify(host: &mut dyn ServerHost, player: u128, key: &str) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, Text::translate(key, Vec::new()));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for RequesterCard {
    fn on_item_use_first(&self, side: HostSide<'_>, event: &mut OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None };
        let pos = event.click.pos;
        if !is_requester_at(&*host, pos) {
            return None;
        }
        let dim = host.dimension().to_owned();
        let player = event.click.player;
        let mut data = custom_data(event.stack);
        if sneaking(&*host, player) {
            let state = snapshot(&dim, pos)?;
            data.insert(js(SETTINGS), Tag::Compound(export_memory_card(&state)));
            data.insert(js(SETTINGS_FROM), Tag::String(js(REQUESTER_BLOCK)));
            data.remove(&js(P2P_FREQUENCY));
            let card = with_custom_data(event.stack, data)?;
            let held = host.player(player)?.entity();
            let _ = LivingRef::new(held).set_hand_item(host, event.click.hand, Some(card));
            notify(host, player, "chat.ae2.SavedSettings");
            return Some(InteractionResult::SuccessServer);
        }
        let (Some(Tag::Compound(saved)), Some(Tag::String(from))) =
            (data.get(&js(SETTINGS)).cloned(), data.get(&js(SETTINGS_FROM)).cloned())
        else {
            return None;
        };
        if from.to_string_lossy() != REQUESTER_BLOCK {
            notify(host, player, "chat.ae2.InvalidMachine");
            return Some(InteractionResult::SuccessServer);
        }
        if mutate_state(&dim, pos, |state| {
            import_memory_card(state, &saved);
        }) {
            ui::sync_viewers(host, &dim, pos);
        }
        notify(host, player, "chat.ae2.LoadedSettings");
        Some(InteractionResult::SuccessServer)
    }
}
