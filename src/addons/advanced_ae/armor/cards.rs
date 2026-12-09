//! Hover tooltips of the Quantum Upgrade Base card and the 23 upgrade cards (`QuantumUpgradeBaseItem.appendHoverText`).

use super::wire::{CARDS, CardSpec, PIECES, UPGRADE_BASE};
use mod_api::{ClientHost, ItemPart, Registrar, Text, TooltipEvent};

const GRAY: u32 = 0xFFAA_AAAA;
/// AE2's Tooltips.NUMBER_TEXT.
const NUMBER: u32 = 0xFF88_6EFF;

/// (card, `gui.tooltips.advanced_ae.<name>Tooltip`, whether the line shows the card's number), in `CARDS` order.
const TIPS: [(&str, &str, bool); 23] = [
    (crate::addons::advanced_ae::WALK_SPEED_CARD, "WalkSpeed", false),
    (crate::addons::advanced_ae::SPRINT_SPEED_CARD, "SprintSpeed", false),
    (crate::addons::advanced_ae::STEP_ASSIST_CARD, "StepAssist", true),
    (crate::addons::advanced_ae::JUMP_HEIGHT_CARD, "JumpHeight", true),
    (crate::addons::advanced_ae::LAVA_IMMUNITY_CARD, "LavaImmunity", false),
    (crate::addons::advanced_ae::FLIGHT_CARD, "Flight", false),
    (crate::addons::advanced_ae::WATER_BREATHING_CARD, "WaterBreathing", false),
    (crate::addons::advanced_ae::AUTO_FEEDING_CARD, "AutoFeed", false),
    (crate::addons::advanced_ae::AUTO_STOCK_CARD, "AutoStock", false),
    (crate::addons::advanced_ae::MAGNET_CARD, "Magnet", true),
    (crate::addons::advanced_ae::HP_BUFFER_CARD, "HpBuffer", true),
    (crate::addons::advanced_ae::EVASION_CARD, "Evasion", true),
    (crate::addons::advanced_ae::REGENERATION_CARD, "Regeneration", false),
    (crate::addons::advanced_ae::STRENGTH_CARD, "Strength", true),
    (crate::addons::advanced_ae::ATTACK_SPEED_CARD, "AttackSpeed", true),
    (crate::addons::advanced_ae::LUCK_CARD, "Luck", true),
    (crate::addons::advanced_ae::REACH_CARD, "Reach", true),
    (crate::addons::advanced_ae::SWIM_SPEED_CARD, "SwimSpeed", false),
    (crate::addons::advanced_ae::NIGHT_VISION_CARD, "NightVision", false),
    (crate::addons::advanced_ae::FLIGHT_DRIFT_CARD, "FlightDrift", false),
    (crate::addons::advanced_ae::RECHARGING_CARD, "Recharging", false),
    (crate::addons::advanced_ae::PORTABLE_WORKBENCH_CARD, "PortableWorkbench", false),
    (crate::addons::advanced_ae::PICK_CRAFT_CARD, "PickCraft", false),
];

fn tooltip_key(name: &str) -> String {
    format!("gui.tooltips.advanced_ae.{name}Tooltip")
}

fn item_name(item: &str) -> Text {
    Text::translate(format!("item.{}", item.replace(':', ".")), Vec::new())
}

/// The armor pieces that take `card`, as item ids.
fn pieces_of(card: &CardSpec) -> impl Iterator<Item = &'static str> + '_ {
    PIECES.iter().filter(|(_, piece, _)| card.pieces.contains(piece)).map(|(item, _, _)| *item)
}

/// The lines of card or base item `id`; none for any other item.
fn tooltip_lines(id: &str) -> Vec<(Text, u32)> {
    if id == UPGRADE_BASE {
        return vec![(Text::translate(tooltip_key("UpgradeBase"), Vec::new()), GRAY)];
    }
    let Some(card) = CARDS.iter().find(|c| c.id == id) else { return Vec::new() };
    let Some((_, name, numbered)) = TIPS.iter().find(|(tip, _, _)| *tip == id) else { return Vec::new() };
    let args = if *numbered { vec![Text::literal(card.max.to_string())] } else { Vec::new() };
    let mut lines = vec![
        (Text::translate(tooltip_key("QuantumUpgrade"), Vec::new()), NUMBER),
        (Text::translate(tooltip_key(name), args), GRAY),
        (Text::literal(""), GRAY),
        (Text::translate(tooltip_key("Upgrade"), Vec::new()), GRAY),
    ];
    lines.extend(pieces_of(card).map(|piece| (item_name(piece), GRAY)));
    lines
}

struct CardPart {
    id: &'static str,
}

#[mod_api::sunrise_part]
impl ItemPart for CardPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        for line in tooltip_lines(self.id) {
            let _ = event.lines.push(line);
        }
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for id in std::iter::once(UPGRADE_BASE).chain(CARDS.iter().map(|c| c.id)) {
        let key = r.item_key(id);
        r.item_part(key, CardPart { id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::armor::wire::Piece;
    use mod_api::text::TextContent;

    fn lang() -> mod_api::serde_json::Map<String, mod_api::serde_json::Value> {
        mod_api::serde_json::from_str(include_str!("../../../../assets/advanced_ae/lang/en_us.json")).unwrap()
    }

    fn key_of(text: &Text) -> &str {
        match &text.content {
            TextContent::Translatable { key, .. } => key,
            other => panic!("not a translation: {other:?}"),
        }
    }

    fn arguments(text: &Text) -> Vec<&str> {
        let TextContent::Translatable { arguments, .. } = &text.content else { panic!("not a translation") };
        arguments
            .iter()
            .map(|a| match &a.content {
                TextContent::Literal(s) => s.as_str(),
                other => panic!("not a literal: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_table_covers_every_card_once_in_order() {
        assert_eq!(TIPS.map(|(id, _, _)| id), CARDS.map(|c| c.id));
    }

    #[test]
    fn the_base_card_shows_only_its_own_line() {
        let lines = tooltip_lines(UPGRADE_BASE);
        assert_eq!(lines.len(), 1);
        assert_eq!(key_of(&lines[0].0), "gui.tooltips.advanced_ae.UpgradeBaseTooltip");
    }

    #[test]
    fn every_card_names_its_type_its_effect_and_the_pieces_that_take_it() {
        let lang = lang();
        for (card, (_, name, numbered)) in CARDS.iter().zip(TIPS) {
            let lines = tooltip_lines(card.id);
            let pieces: Vec<&str> = pieces_of(card).collect();
            assert!(!pieces.is_empty(), "{}", card.id);
            assert_eq!(lines.len(), 4 + pieces.len(), "{}", card.id);
            assert_eq!(key_of(&lines[0].0), "gui.tooltips.advanced_ae.QuantumUpgradeTooltip");
            assert_eq!(lines[0].1, NUMBER);
            assert_eq!(key_of(&lines[1].0), format!("gui.tooltips.advanced_ae.{name}Tooltip"), "{}", card.id);
            assert_eq!(lines[2].0.content, TextContent::Literal(String::new()));
            assert_eq!(key_of(&lines[3].0), "gui.tooltips.advanced_ae.UpgradeTooltip");
            for (line, piece) in lines[4..].iter().zip(&pieces) {
                assert_eq!(key_of(&line.0), format!("item.{}", piece.replace(':', ".")));
                assert!(lang.contains_key(key_of(&line.0)), "{piece}");
            }
            for (text, _) in &lines {
                if matches!(text.content, TextContent::Translatable { .. }) {
                    assert!(lang.contains_key(key_of(text)), "{} lacks {}", card.id, key_of(text));
                }
            }
            let line = lang[key_of(&lines[1].0)].as_str().unwrap();
            assert!(!line.contains("%d"), "{}", card.id);
            assert_eq!(numbered, line.contains("%s"), "{}: the number goes where the text has a %s", card.id);
            assert_eq!(arguments(&lines[1].0).len(), usize::from(numbered), "{}", card.id);
        }
        assert!(lang.contains_key("gui.tooltips.advanced_ae.UpgradeBaseTooltip"));
    }

    #[test]
    fn the_numbers_are_the_configured_maxima() {
        let number = |id| {
            let lines = tooltip_lines(id);
            arguments(&lines[1].0).first().map(|s| s.to_string())
        };
        use crate::addons::advanced_ae as ids;
        let want = [
            (ids::STEP_ASSIST_CARD, "3"),
            (ids::JUMP_HEIGHT_CARD, "3"),
            (ids::HP_BUFFER_CARD, "20"),
            (ids::EVASION_CARD, "30"),
            (ids::STRENGTH_CARD, "10"),
            (ids::ATTACK_SPEED_CARD, "5"),
            (ids::LUCK_CARD, "2"),
            (ids::REACH_CARD, "5"),
            (ids::MAGNET_CARD, "12"),
        ];
        for (id, n) in want {
            assert_eq!(number(id).as_deref(), Some(n), "{id}");
        }
        assert_eq!(TIPS.iter().filter(|(_, _, n)| *n).count(), want.len());
    }

    #[test]
    fn the_pieces_follow_the_upstream_table() {
        let list = |id: &str| pieces_of(CARDS.iter().find(|c| c.id == id).unwrap()).map(|p| p.rsplit('_').next().unwrap().to_owned()).collect::<Vec<_>>();
        use crate::addons::advanced_ae as ids;
        assert_eq!(list(ids::MAGNET_CARD), ["helmet"]);
        assert_eq!(list(ids::FLIGHT_CARD), ["chestplate"]);
        assert_eq!(list(ids::WALK_SPEED_CARD), ["leggings"]);
        assert_eq!(list(ids::EVASION_CARD), ["boots"]);
        assert_eq!(list(ids::RECHARGING_CARD), ["helmet", "chestplate", "leggings", "boots"]);
        assert!(CARDS.iter().all(|c| c.pieces.iter().all(|p| matches!(p, Piece::Head | Piece::Chest | Piece::Legs | Piece::Feet))));
    }

    #[test]
    fn other_items_get_no_lines() {
        assert!(tooltip_lines("advanced_ae:quantum_helmet").is_empty());
    }
}
