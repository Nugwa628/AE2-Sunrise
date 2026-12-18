//! The Quantum Armor item Parts (QuantumArmorBase) and flight cleanup; AE2 adds the "Stored Energy" line itself.

use super::power::{self, FLIGHT_TAG};
use super::wire::{self, HOTKEYS, PIECES, Piece};
use crate::api::player::{PlayerHooks, register_player_hooks};
use crate::api::wireless::link_of;
use mod_api::text::TextStyle;
use mod_api::{
    ClientHost, DamageItemEvent, Flow, Host, HostSide, InventoryTickEvent, ItemPart, ItemPlace,
    MakesPiglinsNeutralEvent, PlayerRef, Registrar, ServerHost, Text, TooltipEvent,
};

const GRAY: u32 = 0xFFAA_AAAA;
const DARK_GRAY: u32 = 0xFF55_5555;
const GREEN: u32 = 0xFF55_FF55;
const RED: u32 = 0xFFFF_5555;
/// AE2's Tooltips.NUMBER_TEXT.
const NUMBER: u32 = 0xFF88_6EFF;

struct ArmorPart {
    piece: Piece,
}

#[mod_api::sunrise_part]
impl ItemPart for ArmorPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if event.slot != self.piece.slot() {
            return;
        }
        let ItemPlace::PlayerSlot { player, .. } = *event.place else { return };
        let Some(player) = host.player(player) else { return };
        power::tick(host, player, self.piece, event.place);
    }

    fn damage_item(&self, host: &mut dyn ServerHost, event: &mut DamageItemEvent<'_>) -> Flow {
        power::pay_wear(host, event, self.piece);
        Flow::Cancel
    }

    fn makes_piglins_neutral(&self, _host: &dyn Host, event: &mut MakesPiglinsNeutralEvent<'_>) {
        event.neutral = true;
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let key = host
            .mod_key_mapping("ae2", HOTKEYS[0].0)
            .ok()
            .and_then(|mapping| mapping.translated_key_message(host).ok());
        let installed: Vec<usize> = wire::installed(event.stack).into_iter().map(|(card, _)| card).collect();
        for line in tooltip_lines(self.piece, key, link_of(event.stack).is_some(), &installed) {
            let _ = event.lines.push(line);
        }
    }
}

fn gray() -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some("gray".to_owned());
    style
}

fn line(key: &str, english: &str) -> Text {
    Text::translate_with_fallback(key, english, Vec::new())
}

/// QuantumArmorBase.appendHoverText; `installed` holds `CARDS` indices.
fn tooltip_lines(piece: Piece, hotkey: Option<Text>, linked: bool, installed: &[usize]) -> Vec<(Text, u32)> {
    let mut lines = Vec::new();
    if let Some(hotkey) = hotkey {
        let hint = Text::translate_with_fallback(
            "gui.tooltips.advanced_ae.QuantumArmorHotkeyTooltip",
            "Press [%s] with this equipped to configure.",
            vec![hotkey.with_style(gray())],
        );
        lines.push((hint, DARK_GRAY));
    }
    match piece {
        Piece::Chest => lines.push((
            line("gui.tooltips.advanced_ae.QuantumArmorStableFootingTooltip", "Negates mining speed penalty when flying."),
            NUMBER,
        )),
        Piece::Feet => lines.push((
            line("gui.tooltips.advanced_ae.QuantumArmorFallDamageTooltip", "Negates fall damage when worn."),
            NUMBER,
        )),
        Piece::Head | Piece::Legs => {}
    }
    lines.push(if linked {
        (line("gui.ae2.Linked", "Linked"), GREEN)
    } else {
        (line("gui.ae2.Unlinked", "Unlinked"), RED)
    });
    lines.push((Text::literal(""), GRAY));
    lines.push((line("gui.tooltips.advanced_ae.QuantumArmorTooltip", "Upgrades:"), GRAY));
    for id in power::upgrades_of(piece) {
        let name = Text::translate(format!("item.{}", id.replace(':', ".")), Vec::new());
        lines.push(if power::card(id).is_some_and(|card| installed.contains(&card)) {
            (name, GREEN)
        } else {
            (name.append(line("gui.tooltips.advanced_ae.UpgradeNotInstalled", " (Not Installed)")), DARK_GRAY)
        });
    }
    lines
}

struct FlightCleanup;

impl PlayerHooks for FlightCleanup {
    /// Takes back the flight the card gave once the worn chestplate no longer gives it.
    fn player_tick_pre(&self, host: HostSide, player: PlayerRef) {
        let HostSide::Server(host) = host else { return };
        let entity = player.entity();
        if !entity.tags(&*host).is_some_and(|tags| tags.contains(FLIGHT_TAG)) {
            return;
        }
        if power::flight_active(host, player.uuid()) {
            return;
        }
        // Creative and spectator flight belongs to the game mode.
        let by_mode = player.is_creative(&*host) == Some(true) || player.is_spectator(&*host) == Some(true);
        if !by_mode {
            let Some(mut abilities) = player.abilities(&*host) else { return };
            abilities.may_fly = false;
            abilities.flying = false;
            if !player.set_abilities(host, abilities) {
                return;
            }
        }
        entity.remove_tag(host, FLIGHT_TAG);
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    power::register(r);
    for (item, piece, _) in PIECES {
        let key = r.item_key(item);
        r.item_part(key, ArmorPart { piece });
    }
    register_player_hooks(&FlightCleanup);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae as ids;

    fn colors(lines: &[(Text, u32)]) -> Vec<u32> {
        lines.iter().map(|(_, c)| *c).collect()
    }

    #[test]
    fn the_tooltip_marks_installed_cards_and_the_link() {
        let hp = power::card(ids::HP_BUFFER_CARD).unwrap();
        let lines = tooltip_lines(Piece::Chest, Some(Text::literal("N")), true, &[hp]);
        let upgrades = [DARK_GRAY, GREEN, DARK_GRAY, DARK_GRAY, DARK_GRAY, DARK_GRAY, DARK_GRAY, DARK_GRAY];
        assert_eq!(colors(&lines[..5]), [DARK_GRAY, NUMBER, GREEN, GRAY, GRAY]);
        assert_eq!(colors(&lines[5..]), upgrades);
        let bare = tooltip_lines(Piece::Head, None, false, &[]);
        assert_eq!(colors(&bare[..3]), [RED, GRAY, GRAY]);
        assert_eq!(bare.len(), 3 + 8);
    }

    #[test]
    fn the_pieces_can_wear_so_that_wear_reaches_damage_item() {
        let files = [
            include_str!("../../../../data/advanced_ae/sunrise/item/quantum_helmet.json"),
            include_str!("../../../../data/advanced_ae/sunrise/item/quantum_chestplate.json"),
            include_str!("../../../../data/advanced_ae/sunrise/item/quantum_leggings.json"),
            include_str!("../../../../data/advanced_ae/sunrise/item/quantum_boots.json"),
        ];
        for (file, (item, _, _)) in files.into_iter().zip(PIECES) {
            let json: mod_api::serde_json::Value = mod_api::serde_json::from_str(file).unwrap();
            let piece = item.rsplit('_').next().unwrap();
            assert_eq!(json["template"].as_str(), Some(format!("minecraft:netherite_{piece}").as_str()));
            // An unbreakable stack is never asked about wear, so it would never cost AE.
            assert!(json["components"].get("minecraft:unbreakable").is_none(), "{item}");
        }
    }
}
