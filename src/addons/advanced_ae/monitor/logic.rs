//! The Throughput Monitor's logic (`ThroughputMonitorPart`, `ThroughputCache`): a rate over a window of samples, its
//! text and colour, and the configurator's routine cycle; `docs/addons/advanced_ae/slices/aae6.md` §0.4.

use crate::addons::advanced_ae::crafter::wire::{CACHE_SIZE, CONFIGURATOR, Routine};
use crate::api::AmountFormat;
use crate::api::hosts::{MonitorLogic, MonitorView};
use crate::api::storage::key_to_string;
use mod_api::{ClientHost, Compound, JavaString, Tag};

/// Server ticks between samples; the logic runs every 10, so every other call samples.
const SAMPLE_EVERY: u64 = 20;
const TICKS_PER_SECOND: u64 = 20;
const OPAQUE: u32 = 0xFF00_0000;
/// AEColor.GREEN and RED `mediumVariant`, for a rising and a falling rate.
const GREEN: u32 = OPAQUE | 6_349_614;
const RED: u32 = OPAQUE | 16_711_740;
/// The monitor's contrast text colour, fluix's black, for a steady rate.
const STEADY: u32 = OPAQUE;

// The logic's own data (`MonitorLogic`'s compound).
const ROUTINE: &str = "routine";
const CACHE: &str = "cache";
const KEY: &str = "key";
const TEXT: &str = "text";
const COLOR: &str = "color";

/// The one logic of `advanced_ae:throughput_monitor`; sized so its address is its identity.
pub(super) static LOGIC: ThroughputLogic = ThroughputLogic(0);

pub(super) struct ThroughputLogic(#[allow(dead_code)] u8);

/// One reading of the shown amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    pub(super) amount: i64,
    pub(super) tick: u64,
}

/// What a routine's value is per: 1, 20, 1200 and 12000 ticks.
pub(super) fn rate_ticks(routine: Routine) -> i64 {
    match routine {
        Routine::Tick => 1,
        Routine::Second => TICKS_PER_SECOND as i64,
        Routine::Minute => 60 * TICKS_PER_SECOND as i64,
        Routine::TenMinute => 600 * TICKS_PER_SECOND as i64,
    }
}

/// The ticks of samples a routine averages over: 10 s, 20 s, half and five times the cache size in seconds.
pub(super) fn window_ticks(routine: Routine) -> u64 {
    let seconds = match routine {
        Routine::Tick => 10,
        Routine::Second => 20,
        Routine::Minute => CACHE_SIZE as u64 / 2,
        Routine::TenMinute => CACHE_SIZE as u64 * 5,
    };
    seconds * TICKS_PER_SECOND
}

fn suffix(routine: Routine) -> &'static str {
    match routine {
        Routine::Tick => "/t",
        Routine::Second => "/s",
        Routine::Minute => "/m",
        Routine::TenMinute => "/10m",
    }
}

/// The configurator's cycle: tick, second, minute, ten minutes, and round again.
pub(super) fn next_routine(routine: Routine) -> Routine {
    match routine {
        Routine::Tick => Routine::Second,
        Routine::Second => Routine::Minute,
        Routine::Minute => Routine::TenMinute,
        Routine::TenMinute => Routine::Tick,
    }
}

fn routine_from(ordinal: i64) -> Option<Routine> {
    [Routine::Tick, Routine::Second, Routine::Minute, Routine::TenMinute].into_iter().find(|r| *r as i64 == ordinal)
}

/// Pushes a reading onto the newest-first cache: one per tick, at most `CACHE_SIZE`; a clock gone backwards (a
/// restarted grid) drops the older readings.
pub(super) fn push(cache: &mut Vec<Sample>, amount: i64, tick: u64) {
    match cache.first() {
        Some(newest) if newest.tick == tick => return,
        Some(newest) if newest.tick > tick => cache.clear(),
        _ => {}
    }
    cache.insert(0, Sample { amount, tick });
    cache.truncate(CACHE_SIZE);
}

/// ThroughputCache.averagePerTick: the mean of `Δamount / Δtick` between neighbouring readings no older than `window`
/// ticks before the newest; 0 with fewer than two.
pub(super) fn average_per_tick(cache: &[Sample], window: u64) -> f64 {
    let Some(newest) = cache.first() else { return 0.0 };
    let inside = cache.iter().take_while(|s| newest.tick.saturating_sub(s.tick) <= window).collect::<Vec<_>>();
    let rates = inside
        .windows(2)
        .filter(|pair| pair[0].tick > pair[1].tick)
        .map(|pair| (pair[0].amount - pair[1].amount) as f64 / (pair[0].tick - pair[1].tick) as f64)
        .collect::<Vec<_>>();
    if rates.is_empty() { 0.0 } else { rates.iter().sum::<f64>() / rates.len() as f64 }
}

/// The face's second line and its ARGB colour: signed, per the routine's unit, green rising, red falling; "-" with
/// no readings. `format` writes a whole amount as the slot does.
pub(super) fn rate_line(cache: &[Sample], routine: Routine, format: impl Fn(i64) -> String) -> (String, u32) {
    if cache.is_empty() {
        return ("-".to_owned(), STEADY);
    }
    let value = average_per_tick(cache, window_ticks(routine)) * rate_ticks(routine) as f64;
    let magnitude = value.abs();
    let body = if magnitude > 10.0 || value == 0.0 { format(magnitude.round() as i64) } else { format!("{magnitude:.2}") };
    let (sign, color) = if value > 0.0 {
        ("+", GREEN)
    } else if value < 0.0 {
        ("-", RED)
    } else {
        ("", STEADY)
    };
    (format!("{sign}{body}{}", suffix(routine)), color)
}

fn name(key: &str) -> JavaString {
    JavaString::from(key)
}

/// The saved routine; the second unless set.
fn routine_of(own: &Compound) -> Routine {
    match own.get(&name(ROUTINE)) {
        Some(Tag::Byte(b)) => routine_from(i64::from(*b)).unwrap_or(Routine::Second),
        _ => Routine::Second,
    }
}

/// The cache saved as a long array of `(amount, tick)` pairs, newest first.
fn read_cache(own: &Compound) -> Vec<Sample> {
    match own.get(&name(CACHE)) {
        Some(Tag::LongArray(longs)) => {
            longs.as_chunks::<2>().0.iter().map(|[amount, tick]| Sample { amount: *amount, tick: *tick as u64 }).collect()
        }
        _ => Vec::new(),
    }
}

fn write_cache(own: &mut Compound, cache: &[Sample]) {
    own.insert(name(CACHE), Tag::LongArray(cache.iter().flat_map(|s| [s.amount, s.tick as i64]).collect()));
}

/// The saved second line; none until a tick wrote one.
fn face_line(own: &Compound) -> Option<(String, u32)> {
    let Some(Tag::String(text)) = own.get(&name(TEXT)) else { return None };
    let color = match own.get(&name(COLOR)) {
        Some(Tag::Int(c)) => *c as u32,
        _ => STEADY,
    };
    Some((text.to_string_lossy().to_string(), color))
}

impl MonitorLogic for ThroughputLogic {
    fn tick(&self, view: &MonitorView<'_>, own: &mut Compound) {
        let Some(key) = view.key.filter(|_| view.active) else {
            for field in [CACHE, KEY, TEXT, COLOR] {
                own.remove(&name(field));
            }
            return;
        };
        let key_str = key_to_string(key);
        let prev_key = match own.get(&name(KEY)) {
            Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()),
            _ => None,
        };
        let mut cache = if prev_key.as_deref() == Some(key_str.as_str()) { read_cache(own) } else { Vec::new() };
        if view.game_tick.is_multiple_of(SAMPLE_EVERY) {
            push(&mut cache, view.amount, view.game_tick);
        }
        let (text, color) = rate_line(&cache, routine_of(own), |n| key.format_amount(n, AmountFormat::Slot));
        own.insert(name(KEY), Tag::String(name(&key_str)));
        write_cache(own, &cache);
        own.insert(name(TEXT), Tag::String(name(&text)));
        own.insert(name(COLOR), Tag::Int(color as i32));
    }

    fn use_with(&self, held: &str, own: &mut Compound) -> bool {
        if held != CONFIGURATOR {
            return false;
        }
        own.insert(name(ROUTINE), Tag::Byte(next_routine(routine_of(own)) as i8));
        // The old unit's text is blanked until the next tick writes the new one.
        own.insert(name(TEXT), Tag::String(name("")));
        true
    }

    fn line(&self, _host: &dyn ClientHost, own: &Compound) -> Option<(String, u32)> {
        face_line(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::AeKey;

    fn sample(amount: i64, tick: u64) -> Sample {
        Sample { amount, tick }
    }

    fn slot_text(n: i64) -> String {
        AeKey::item("minecraft:iron_ingot", "", 0, 0).format_amount(n, AmountFormat::Slot)
    }

    fn view(key: Option<&AeKey>, amount: i64, active: bool, game_tick: u64) -> MonitorView<'_> {
        MonitorView { key, amount, craftable: false, active, game_tick }
    }

    #[test]
    fn the_logic_has_a_size_so_its_address_is_its_own() {
        assert!(std::mem::size_of::<ThroughputLogic>() > 0);
    }

    #[test]
    fn routines_keep_their_units_and_windows() {
        let all = [Routine::Tick, Routine::Second, Routine::Minute, Routine::TenMinute];
        assert_eq!(all.map(rate_ticks), [1, 20, 1200, 12000]);
        assert_eq!(all.map(window_ticks), [200, 400, 800, 8000]);
        assert_eq!(all.map(suffix), ["/t", "/s", "/m", "/10m"]);
        assert_eq!(all.map(|r| r as i64), [0, 1, 2, 3]);
        assert_eq!(all.map(|r| routine_from(r as i64)), all.map(Some));
        assert_eq!(routine_from(4), None);
    }

    #[test]
    fn the_routine_cycles_through_all_four() {
        let mut r = Routine::Tick;
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(r);
            r = next_routine(r);
        }
        assert_eq!(seen, [Routine::Tick, Routine::Second, Routine::Minute, Routine::TenMinute, Routine::Tick]);
    }

    #[test]
    fn push_keeps_newest_first_one_per_tick_and_the_cache_size() {
        let mut cache = Vec::new();
        push(&mut cache, 5, 20);
        push(&mut cache, 6, 20);
        push(&mut cache, 9, 40);
        assert_eq!(cache, [sample(9, 40), sample(5, 20)]);
        for i in 0..200 {
            push(&mut cache, i, 60 + 20 * i as u64);
        }
        assert_eq!(cache.len(), CACHE_SIZE);
        assert_eq!(cache[0], sample(199, 60 + 20 * 199));
    }

    #[test]
    fn a_clock_gone_backwards_drops_the_old_readings() {
        let mut cache = vec![sample(9, 4000), sample(5, 3980)];
        push(&mut cache, 7, 20);
        assert_eq!(cache, [sample(7, 20)]);
    }

    #[test]
    fn average_per_tick_is_the_mean_of_neighbouring_slopes() {
        assert_eq!(average_per_tick(&[], 400), 0.0);
        assert_eq!(average_per_tick(&[sample(50, 100)], 400), 0.0);
        // Slopes 100/20 = 5 and 0/20 = 0.
        assert_eq!(average_per_tick(&[sample(200, 100), sample(100, 80), sample(100, 60)], 400), 2.5);
        // Falling stock is negative.
        assert_eq!(average_per_tick(&[sample(0, 40), sample(40, 20)], 400), -2.0);
    }

    #[test]
    fn average_per_tick_ignores_readings_older_than_the_window() {
        let cache = [sample(300, 100), sample(200, 80), sample(0, 20)];
        // 100/20 = 5 only: the third reading is 80 ticks back.
        assert_eq!(average_per_tick(&cache, 60), 5.0);
        assert_eq!(average_per_tick(&cache, 80), (5.0 + 200.0 / 60.0) / 2.0);
        // Readings 20 apart that share a tick contribute no slope.
        assert_eq!(average_per_tick(&[sample(9, 20), sample(1, 20)], 400), 0.0);
    }

    #[test]
    fn each_rate_mode_scales_the_average_and_names_its_unit() {
        // Half an item a tick: 100 more every 200 ticks.
        let cache = [sample(100, 200), sample(0, 0)];
        let line = |routine| rate_line(&cache, routine, slot_text);
        assert_eq!(line(Routine::Tick), ("+0.50/t".to_owned(), GREEN));
        assert_eq!(line(Routine::Second), ("+10.00/s".to_owned(), GREEN));
        assert_eq!(line(Routine::Minute), ("+600/m".to_owned(), GREEN));
        assert_eq!(line(Routine::TenMinute), ("+6000/10m".to_owned(), GREEN));
    }

    #[test]
    fn text_is_whole_above_ten_and_two_places_up_to_it() {
        let text = |amount: i64| rate_line(&[sample(amount, 20), sample(0, 0)], Routine::Second, slot_text).0;
        // 20 ticks in a second: the amount is the per-second value.
        assert_eq!(text(10), "+10.00/s");
        assert_eq!(text(11), "+11/s");
        assert_eq!(text(3), "+3.00/s");
        assert_eq!(text(12_345), "+12K/s");
        assert_eq!(text(-11), "-11/s");
        assert_eq!(text(-3), "-3.00/s");
    }

    #[test]
    fn colour_follows_the_sign_and_zero_is_the_steady_black() {
        let colour = |amount: i64| rate_line(&[sample(amount, 20), sample(0, 0)], Routine::Second, slot_text);
        assert_eq!(colour(50), ("+50/s".to_owned(), 0xFF60_E32E));
        assert_eq!(colour(-50), ("-50/s".to_owned(), 0xFFFF_003C));
        assert_eq!(colour(0), ("0/s".to_owned(), 0xFF00_0000));
    }

    #[test]
    fn no_readings_say_a_dash_and_one_reading_says_zero() {
        assert_eq!(rate_line(&[], Routine::Minute, slot_text), ("-".to_owned(), STEADY));
        assert_eq!(rate_line(&[sample(77, 20)], Routine::Minute, slot_text), ("0/m".to_owned(), STEADY));
    }

    #[test]
    fn use_with_the_configurator_cycles_and_takes_the_use() {
        let mut own = Compound::new();
        assert_eq!(routine_of(&own), Routine::Second);
        let seen = (0..4)
            .map(|_| {
                assert!(LOGIC.use_with(CONFIGURATOR, &mut own));
                routine_of(&own)
            })
            .collect::<Vec<_>>();
        assert_eq!(seen, [Routine::Minute, Routine::TenMinute, Routine::Tick, Routine::Second]);
    }

    #[test]
    fn use_with_anything_else_leaves_the_use_to_ae2() {
        let mut own = Compound::new();
        for held in ["", "minecraft:stick", "ae2:certus_quartz_wrench", "advanced_ae:throughput_monitor"] {
            assert!(!LOGIC.use_with(held, &mut own), "{held}");
        }
        assert!(own.is_empty());
    }

    #[test]
    fn a_routine_change_blanks_the_text_until_the_next_tick() {
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut own = Compound::new();
        LOGIC.tick(&view(Some(&iron), 100, true, 0), &mut own);
        assert_eq!(face_line(&own).map(|d| d.0), Some("0/s".to_owned()));
        assert!(LOGIC.use_with(CONFIGURATOR, &mut own));
        assert_eq!(face_line(&own).map(|d| d.0), Some(String::new()));
        LOGIC.tick(&view(Some(&iron), 100, true, 10), &mut own);
        assert_eq!(face_line(&own).map(|d| d.0), Some("0/m".to_owned()));
    }

    #[test]
    fn tick_samples_every_twenty_ticks_and_reports_the_rate() {
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut own = Compound::new();
        LOGIC.tick(&view(Some(&iron), 0, true, 0), &mut own);
        LOGIC.tick(&view(Some(&iron), 0, true, 10), &mut own);
        assert_eq!(read_cache(&own), [sample(0, 0)]);
        LOGIC.tick(&view(Some(&iron), 40, true, 20), &mut own);
        assert_eq!(read_cache(&own), [sample(40, 20), sample(0, 0)]);
        // 40 over 20 ticks: 2 a tick, 40 a second.
        assert_eq!(face_line(&own), Some(("+40/s".to_owned(), GREEN)));
        LOGIC.tick(&view(Some(&iron), 40, true, 30), &mut own);
        assert_eq!(read_cache(&own).len(), 2);
    }

    #[test]
    fn tick_clears_the_cache_when_inactive_or_nothing_is_shown_but_keeps_the_routine() {
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut own = Compound::new();
        assert!(LOGIC.use_with(CONFIGURATOR, &mut own));
        LOGIC.tick(&view(Some(&iron), 5, true, 20), &mut own);
        assert!(!read_cache(&own).is_empty());
        LOGIC.tick(&view(Some(&iron), 0, false, 40), &mut own);
        assert!(read_cache(&own).is_empty());
        assert_eq!(face_line(&own), None);
        LOGIC.tick(&view(Some(&iron), 5, true, 60), &mut own);
        LOGIC.tick(&view(None, 0, true, 80), &mut own);
        assert!(read_cache(&own).is_empty());
        assert_eq!(face_line(&own), None);
        assert_eq!(routine_of(&own), Routine::Minute);
    }

    #[test]
    fn the_face_reads_the_saved_text_and_colour() {
        let mut own = Compound::new();
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        LOGIC.tick(&view(Some(&iron), 0, true, 0), &mut own);
        LOGIC.tick(&view(Some(&iron), -60, true, 20), &mut own);
        assert_eq!(face_line(&own), Some(("-60/s".to_owned(), RED)));
    }
}
