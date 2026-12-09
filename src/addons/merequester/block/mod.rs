mod card;

use crate::addons::extendedae::machine_kit::orient;
use crate::addons::merequester::REQUESTER_BLOCK;
use crate::addons::merequester::logic::{
    self, DEFAULT_IDLE_ENERGY, DEFAULT_REQUEST_LIMIT, DEFAULT_REQUIRE_CHANNEL, MAX_REQUEST_LIMIT,
    MIN_REQUEST_LIMIT, RequestSlot, RequestStatus, RequesterConfig, RequesterState,
};
use crate::addons::merequester::ui;
use crate::api::Pos;
use crate::api::crafting::CraftingLink;
use crate::api::device::{DeviceNode, device_status, remove_device_node, report_device_node};
pub(crate) use crate::api::device::custom_name_of;
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, RwLock};

#[cfg(test)]
#[path = "../../../mp_tests/merequester_block.rs"]
pub(crate) mod mp_tests;

pub(crate) const REQUESTER_MENU: &str = "merequester:requester";

const NBT_SLOTS: &str = "merequester_slots";
const NBT_MEMORY_SLOTS: &str = "merequester_memory_slots";
const ALL_SIDES: u8 = 0b0011_1111;

struct Entry {
    state: RequesterState,
    dirty: bool,
    name: Option<String>,
}

static STATES: LazyLock<Mutex<HashMap<(String, Pos), Entry>>> = LazyLock::new(Mutex::default);
static CONFIG: LazyLock<RwLock<RequesterConfig>> =
    LazyLock::new(|| RwLock::new(RequesterConfig::default()));

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let ty = r
        .block_entity_type(REQUESTER_BLOCK)
        .blocks(&[REQUESTER_BLOCK])
        .ticker_when(|_, _, _| true)
        .build();
    let _ = r.block_entity_part(&ty, RequesterBlock);
    card::register(r);
}

pub(crate) fn config() -> RequesterConfig {
    *CONFIG.read().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn set_config(cfg: RequesterConfig) {
    *CONFIG.write().unwrap_or_else(|e| e.into_inner()) = sanitize_config(cfg);
}

pub(crate) fn sanitize_config(cfg: RequesterConfig) -> RequesterConfig {
    let requests = cfg.requests.clamp(MIN_REQUEST_LIMIT, MAX_REQUEST_LIMIT);
    let idle_energy = if cfg.idle_energy.is_finite() {
        cfg.idle_energy.max(0.0)
    } else {
        DEFAULT_IDLE_ENERGY
    };
    RequesterConfig { requests, idle_energy, require_channel: cfg.require_channel }
}

pub(crate) fn parse_config_entries<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> RequesterConfig {
    let mut cfg = RequesterConfig {
        requests: DEFAULT_REQUEST_LIMIT,
        idle_energy: DEFAULT_IDLE_ENERGY,
        require_channel: DEFAULT_REQUIRE_CHANNEL,
    };
    for (k, v) in entries {
        match k.trim() {
            "requester.requests" => {
                if let Ok(n) = v.trim().parse::<usize>() {
                    cfg.requests = n;
                }
            }
            "requester.idle_energy" => {
                if let Ok(e) = v.trim().parse::<f64>() {
                    cfg.idle_energy = e;
                }
            }
            "requester.require_channel" => {
                if let Ok(b) = v.trim().parse::<bool>() {
                    cfg.require_channel = b;
                }
            }
            _ => {}
        }
    }
    sanitize_config(cfg)
}

pub(crate) fn forget_all() {
    STATES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn snapshot(dimension: &str, pos: Pos) -> Option<RequesterState> {
    let map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    map.get(&(dimension.to_owned(), pos)).map(|e| e.state.clone())
}

/// Every requester this module holds state for in `dimension` (loaded or not yet unloaded), any order.
#[allow(dead_code)] // Called by mr2-terminal.
pub(crate) fn requesters_in(dimension: &str) -> Vec<Pos> {
    let map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    map.keys().filter(|(d, _)| d == dimension).map(|(_, pos)| *pos).collect()
}

/// The requester's anvil name (RequesterBlockEntity.hasCustomName), None for the default name.
#[allow(dead_code)] // Called by mr2-terminal.
pub(crate) fn display_name(dimension: &str, pos: Pos) -> Option<String> {
    let map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    map.get(&(dimension.to_owned(), pos)).and_then(|e| e.name.clone())
}

pub(crate) fn mutate_state<F>(dimension: &str, pos: Pos, f: F) -> bool
where
    F: FnOnce(&mut RequesterState),
{
    let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = map.get_mut(&(dimension.to_owned(), pos)) else {
        return false;
    };
    f(&mut entry.state);
    entry.dirty = true;
    true
}

// Direction 3D order: 0=down, 1=up, 2=north, 3=south, 4=west, 5=east.
pub(crate) fn side_index(facing: &str) -> u8 {
    match facing {
        "down" => 0,
        "up" => 1,
        "north" => 2,
        "south" => 3,
        "west" => 4,
        "east" => 5,
        _ => 2,
    }
}

pub(crate) fn exposed_sides(facing: &str) -> u8 {
    ALL_SIDES & !(1u8 << side_index(facing))
}

pub(crate) fn encode_slots(slots: &[RequestSlot], include_links: bool) -> Tag {
    let list = slots
        .iter()
        .map(|slot| {
            let mut c = Compound::new();
            c.insert(js("state"), Tag::Byte(if slot.enabled { 1 } else { 0 }));
            if let Some(ref key) = slot.key {
                c.insert(js("key"), Tag::String(js(&key_to_string(key))));
            }
            c.insert(js("amount"), Tag::Long(slot.amount));
            c.insert(js("batch"), Tag::Long(slot.batch.max(1)));
            if include_links {
                c.insert(js("status"), Tag::Byte(slot.status as i8));
                if let Some(link) = slot.link {
                    c.insert(js("link_id"), Tag::String(js(&format!("{:032x}", link.id()))));
                }
            }
            Tag::Compound(c)
        })
        .collect();
    Tag::List(list)
}

pub(crate) fn decode_slots(tag: &Tag, slot_count: usize, restore_links: bool) -> Vec<RequestSlot> {
    let mut out = vec![RequestSlot::default(); slot_count];
    let Tag::List(items) = tag else {
        return out;
    };
    for (slot, item) in out.iter_mut().zip(items.iter()) {
        let Tag::Compound(c) = item else {
            continue;
        };
        if let Some(Tag::Byte(b)) = c.get(&js("state")) {
            slot.enabled = *b != 0;
        }
        slot.key = match c.get(&js("key")) {
            Some(Tag::String(s)) => key_from_string(&s.to_string_lossy()),
            _ => None,
        };
        if let Some(Tag::Long(n)) = c.get(&js("amount")) {
            slot.amount = *n;
        }
        if let Some(Tag::Long(b)) = c.get(&js("batch")) {
            slot.batch = (*b).max(1);
        }
        if restore_links {
            let raw_status = match c.get(&js("status")) {
                Some(Tag::Byte(v)) => RequestStatus::from_u8(*v as u8),
                _ => RequestStatus::Idle,
            };
            match raw_status {
                RequestStatus::Link => {
                    let parsed = match c.get(&js("link_id")) {
                        Some(Tag::String(s)) => u128::from_str_radix(&s.to_string_lossy(), 16).ok(),
                        _ => None,
                    };
                    if let Some(id) = parsed {
                        slot.status = RequestStatus::Link;
                        slot.link = Some(CraftingLink::from_id(id));
                    } else {
                        slot.status = RequestStatus::Idle;
                        slot.link = None;
                    }
                }
                RequestStatus::Missing => {
                    slot.status = RequestStatus::Missing;
                    slot.link = None;
                }
                RequestStatus::Idle
                | RequestStatus::Request
                | RequestStatus::Plan
                | RequestStatus::Export => {
                    slot.status = RequestStatus::Idle;
                    slot.link = None;
                }
            }
        }
    }
    out
}

pub(crate) fn export_memory_card(state: &RequesterState) -> Compound {
    let mut out = Compound::new();
    out.insert(js(NBT_MEMORY_SLOTS), encode_slots(&state.slots, false));
    out
}

pub(crate) fn import_memory_card(state: &mut RequesterState, data: &Compound) -> bool {
    let Some(tag) = data.get(&js(NBT_MEMORY_SLOTS)) else {
        return false;
    };
    state.slots = decode_slots(tag, state.slots.len(), false);
    true
}

pub(crate) fn apply_memory_card(host: &mut dyn ServerHost, dimension: &str, pos: Pos, data: &Compound) -> bool {
    let mut previous = {
        let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = map.get_mut(&(dimension.to_owned(), pos)) else {
            return false;
        };
        let old = entry.state.clone();
        if !import_memory_card(&mut entry.state, data) {
            return false;
        }
        entry.dirty = true;
        old
    };
    logic::cancel_all_links(host, &mut previous);
    true
}

fn load_from_nbt(dim: &str, pos: Pos, nbt: &Compound) -> RequesterState {
    let count = config().requests;
    let mut state = RequesterState::new(count);
    if let Some(tag) = nbt.get(&js(NBT_SLOTS)) {
        state.slots = decode_slots(tag, count, true);
    }
    let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    map.insert((dim.to_owned(), pos), Entry { state: state.clone(), dirty: false, name: custom_name_of(nbt) });
    state
}

fn ensure_loaded(dim: &str, pos: Pos, nbt: &Compound) -> RequesterState {
    let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
    let key = (dim.to_owned(), pos);
    if let Some(entry) = map.get(&key) {
        return entry.state.clone();
    }
    let count = config().requests;
    let mut state = RequesterState::new(count);
    if let Some(tag) = nbt.get(&js(NBT_SLOTS)) {
        state.slots = decode_slots(tag, count, true);
    }
    map.insert(key, Entry { state: state.clone(), dirty: false, name: custom_name_of(nbt) });
    state
}

fn remove_block_state(host: &mut dyn ServerHost, pos: Pos) {
    let dim = host.dimension().to_owned();
    let removed = {
        let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(&(dim.clone(), pos)).map(|e| e.state)
    };
    ui::evict_viewers(&dim, pos);
    if let Some(mut state) = removed {
        logic::cancel_all_links(host, &mut state);
    }
    remove_device_node(host, pos);
}

fn is_sneaking(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player)
        .map(|p| {
            let e = p.entity();
            e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
        })
        .unwrap_or(false)
}

struct RequesterBlock;

#[mod_api::sunrise_part]
impl BlockPart for RequesterBlock {
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(orient::placement_full(level, event))
    }

    fn use_without_item(
        &self,
        side: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else {
            return Some(InteractionResult::Success);
        };
        if is_sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        let opened = ui::open_menu(host, event.click.player, event.click.pos);
        Some(if opened { InteractionResult::SuccessServer } else { InteractionResult::Pass })
    }

    fn use_item_on(
        &self,
        side: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else {
            return Some(InteractionResult::Success);
        };
        if is_sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        let opened = ui::open_menu(host, event.click.player, event.click.pos);
        Some(if opened { InteractionResult::SuccessServer } else { InteractionResult::Pass })
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        remove_block_state(host, event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for RequesterBlock {
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        if let BlockEntitySideScope::Server(scope) = &mut event.subject {
            let dim = scope.host().dimension().to_owned();
            if let Some((pos, nbt)) = scope.with_view(|v| (v.position(), v.nbt().clone())) {
                let _ = load_from_nbt(&dim, pos, &nbt);
            }
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, nbt)) =
            event.subject.with_view(|v| (v.position(), v.handle(), v.nbt().clone()))
        else {
            return;
        };
        let dim = event.subject.host().dimension().to_owned();
        let _ = ensure_loaded(&dim, pos, &nbt);

        let host = event.subject.host();
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let facing = level
            .block_property(&*host, pos, "facing")
            .map(str::to_owned)
            .unwrap_or_else(|| "north".to_owned());
        let cfg = config();
        let mut node = DeviceNode::new(exposed_sides(&facing), cfg.idle_energy);
        if !cfg.require_channel {
            node = node.without_channel();
        }
        report_device_node(host, pos, node);

        let online_active = device_status(&*host, pos).is_some_and(|s| s.active);
        let mut state = {
            let map = STATES.lock().unwrap_or_else(|e| e.into_inner());
            map.get(&(dim.clone(), pos)).map(|e| e.state.clone())
        }
        .unwrap_or_else(|| RequesterState::new(cfg.requests));

        let ticked_changed = if online_active {
            logic::tick_requester(host, pos, &mut state)
        } else {
            false
        };

        let want_active = if state.is_active() { "true" } else { "false" };
        if level.block_property(&*host, pos, "active").map(str::to_owned).as_deref()
            != Some(want_active)
        {
            let _ = level.set_block_property(
                host,
                pos,
                "active",
                want_active,
                BlockUpdateFlags::from_bits_retain(3),
            );
        }

        let need_save = {
            let mut map = STATES.lock().unwrap_or_else(|e| e.into_inner());
            let entry = map
                .entry((dim.clone(), pos))
                .or_insert_with(|| Entry { state: state.clone(), dirty: false, name: custom_name_of(&nbt) });
            let was_dirty = entry.dirty;
            entry.state = state.clone();
            entry.dirty = false;
            was_dirty || ticked_changed
        };

        if ticked_changed {
            ui::sync_viewers(event.subject.host(), &dim, pos);
        }

        if need_save {
            let encoded = encode_slots(&state.slots, true);
            event.subject.with_view(|mut v| {
                v.set_nbt(js(NBT_SLOTS), Some(encoded));
            });
            let _ = handle.set_changed(event.subject.host());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::AeKey;

    #[test]
    fn config_defaults_and_clamping() {
        let def = RequesterConfig::default();
        assert_eq!(def.requests, 5);
        assert_eq!(def.idle_energy, 5.0);
        assert!(def.require_channel);

        let low = sanitize_config(RequesterConfig {
            requests: 0,
            idle_energy: -10.0,
            require_channel: false,
        });
        assert_eq!(low.requests, MIN_REQUEST_LIMIT);
        assert_eq!(low.idle_energy, 0.0);
        assert!(!low.require_channel);

        let high = sanitize_config(RequesterConfig {
            requests: 999,
            idle_energy: f64::NAN,
            require_channel: true,
        });
        assert_eq!(high.requests, MAX_REQUEST_LIMIT);
        assert_eq!(high.idle_energy, DEFAULT_IDLE_ENERGY);

        let parsed = parse_config_entries([
            ("requester.requests", "12"),
            ("requester.idle_energy", "2.5"),
            ("requester.require_channel", "false"),
        ]);
        assert_eq!(parsed.requests, 12);
        assert_eq!(parsed.idle_energy, 2.5);
        assert!(!parsed.require_channel);
    }

    #[test]
    fn exposed_sides_excludes_front_face() {
        assert_eq!(exposed_sides("down"), 0b0011_1110);
        assert_eq!(exposed_sides("up"), 0b0011_1101);
        assert_eq!(exposed_sides("north"), 0b0011_1011);
        assert_eq!(exposed_sides("south"), 0b0011_0111);
        assert_eq!(exposed_sides("west"), 0b0010_1111);
        assert_eq!(exposed_sides("east"), 0b0001_1111);
        for f in ["down", "up", "north", "south", "west", "east"] {
            assert_eq!(exposed_sides(f).count_ones(), 5);
        }
    }

    #[test]
    fn slot_serialization_round_trip_and_status_rules() {
        let item = AeKey::item("minecraft:oak_planks", "", 0, 0);
        let fluid = AeKey::fluid("minecraft:water", "");
        let link = CraftingLink::from_id(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);

        let slots = vec![
            RequestSlot {
                enabled: true,
                key: Some(item.clone()),
                amount: 64,
                batch: 16,
                status: RequestStatus::Link,
                link: Some(link),
            },
            RequestSlot {
                enabled: false,
                key: Some(fluid.clone()),
                amount: 4000,
                batch: 0,
                status: RequestStatus::Missing,
                link: None,
            },
            RequestSlot {
                enabled: true,
                key: Some(item.clone()),
                amount: 32,
                batch: 4,
                status: RequestStatus::Plan,
                link: None,
            },
            RequestSlot {
                enabled: true,
                key: Some(item.clone()),
                amount: 16,
                batch: 2,
                status: RequestStatus::Export,
                link: None,
            },
        ];

        let tag = encode_slots(&slots, true);
        let decoded = decode_slots(&tag, 5, true);
        assert_eq!(decoded.len(), 5);

        assert_eq!(decoded[0].enabled, true);
        assert_eq!(decoded[0].key, Some(item.clone()));
        assert_eq!(decoded[0].amount, 64);
        assert_eq!(decoded[0].batch, 16);
        assert_eq!(decoded[0].status, RequestStatus::Link);
        assert_eq!(decoded[0].link, Some(link));

        assert_eq!(decoded[1].enabled, false);
        assert_eq!(decoded[1].key, Some(fluid));
        assert_eq!(decoded[1].amount, 4000);
        assert_eq!(decoded[1].batch, 1);
        assert_eq!(decoded[1].status, RequestStatus::Missing);
        assert_eq!(decoded[1].link, None);

        assert_eq!(decoded[2].status, RequestStatus::Idle);
        assert_eq!(decoded[3].status, RequestStatus::Idle);
        assert_eq!(decoded[4], RequestSlot::default());
    }

    #[test]
    fn memory_card_copies_slots_without_links() {
        let item = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut src = RequesterState::new(2);
        src.slots[0] = RequestSlot {
            enabled: true,
            key: Some(item.clone()),
            amount: 128,
            batch: 8,
            status: RequestStatus::Link,
            link: Some(CraftingLink::from_id(42)),
        };

        let card = export_memory_card(&src);
        let mut dst = RequesterState::new(2);
        assert!(import_memory_card(&mut dst, &card));
        assert_eq!(dst.slots[0].key, Some(item));
        assert_eq!(dst.slots[0].amount, 128);
        assert_eq!(dst.slots[0].batch, 8);
        assert_eq!(dst.slots[0].status, RequestStatus::Idle);
        assert_eq!(dst.slots[0].link, None);
    }

    #[test]
    fn snapshot_and_mutate_state_round_trip() {
        let dim = "minecraft:test_mr1_block";
        let pos = [10, 64, -20];
        let _ = ensure_loaded(dim, pos, &Compound::new());
        assert!(mutate_state(dim, pos, |s| {
            s.slots[0].amount = 256;
            s.slots[0].batch = 32;
        }));
        let snap = snapshot(dim, pos).expect("state present");
        assert_eq!(snap.slots[0].amount, 256);
        assert_eq!(snap.slots[0].batch, 32);
        STATES.lock().unwrap().remove(&(dim.to_owned(), pos));
        assert!(snapshot(dim, pos).is_none());
    }

    fn named(name: Tag) -> Compound {
        let mut components = Compound::new();
        components.insert(js("minecraft:custom_name"), name);
        let mut nbt = Compound::new();
        nbt.insert(js("components"), Tag::Compound(components));
        nbt
    }

    #[test]
    fn custom_name_reads_every_saved_form() {
        let mut compound = Compound::new();
        compound.insert(js("text"), Tag::String(js("Beta Stock")));
        for tag in [
            Tag::String(js("Beta Stock")),
            Tag::String(js(r#""Beta Stock""#)),
            Tag::String(js(r#"{"text":"Beta Stock"}"#)),
            Tag::Compound(compound),
        ] {
            assert_eq!(custom_name_of(&named(tag)).as_deref(), Some("Beta Stock"));
        }
        assert_eq!(custom_name_of(&named(Tag::String(js("")))), None);
        assert_eq!(custom_name_of(&named(Tag::Compound(Compound::new()))), None);
        assert_eq!(custom_name_of(&Compound::new()), None);
    }

    #[test]
    fn requesters_are_listed_by_dimension_with_their_names() {
        let (here, there) = ("minecraft:test_mr2_here", "minecraft:test_mr2_there");
        let (a, b, c) = ([1, 64, 1], [2, 64, 1], [3, 64, 1]);
        let _ = ensure_loaded(here, a, &named(Tag::String(js("Alpha"))));
        let _ = load_from_nbt(here, b, &Compound::new());
        let _ = load_from_nbt(there, c, &named(Tag::String(js("Gamma"))));

        let mut listed = requesters_in(here);
        listed.sort_unstable();
        assert_eq!(listed, [a, b]);
        assert_eq!(requesters_in(there), [c]);
        assert!(requesters_in("minecraft:test_mr2_empty").is_empty());
        assert_eq!(display_name(here, a).as_deref(), Some("Alpha"));
        assert_eq!(display_name(here, b), None);
        assert_eq!(display_name(there, c).as_deref(), Some("Gamma"));
        assert_eq!(display_name(there, a), None);

        let mut map = STATES.lock().unwrap();
        for key in [(here, a), (here, b), (there, c)] {
            map.remove(&(key.0.to_owned(), key.1));
        }
    }
}
