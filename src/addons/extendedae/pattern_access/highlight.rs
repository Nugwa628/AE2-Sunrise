//! The highlight button: a blinking red box through walls around a provider, and its position on the action bar.

use crate::api::Pos;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, Text, WorldDepth, WorldDrawContext, WorldLine};
use std::sync::Mutex;

const BLINK_MS: u64 = 500;
const RED: u32 = 0xFFFF_0000;

#[derive(Debug, PartialEq)]
struct Highlight {
    dimension: String,
    pos: Pos,
    side: Option<u8>,
    until: u64,
}

#[derive(Default)]
struct State {
    highlights: Vec<Highlight>,
    /// A click has only a shared host, so the next tick shows its line.
    message: Option<Text>,
}

static STATE: Mutex<State> = Mutex::new(State { highlights: Vec::new(), message: None });

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(super) fn forget() {
    with(|s| *s = State::default());
}

fn block_of(at: [f64; 3]) -> Pos {
    at.map(|c| c.floor() as i32)
}

fn distance_sq(a: Pos, b: Pos) -> f64 {
    (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum()
}

fn duration_ms(distance_sq: f64) -> u64 {
    (600.0 * distance_sq.clamp(1.0, 30.0)) as u64
}

fn message(pos: Pos, dimension: &str, distance: i32) -> Text {
    let colored = |text: String, color: &str| {
        let mut style = TextStyle::default();
        style.color = Some(color.to_owned());
        Text::literal(text).with_style(style)
    };
    Text::translate_with_fallback(
        "chat.ex_pattern_access_terminal.pos",
        "The pattern provider is now highlighted at: %s, Dim: %s (%s blocks away)",
        vec![
            colored(format!("[{}, {}, {}]", pos[0], pos[1], pos[2]), "green"),
            colored(dimension.to_owned(), "aqua"),
            Text::literal(distance.to_string()),
        ],
    )
}

/// Highlights the provider at `pos` (its part side, or the whole block).
pub(super) fn show(host: &dyn ClientHost, pos: Pos, side: Option<u8>) {
    let Some(player) = host.local_player().and_then(|p| p.entity().position(host)) else { return };
    // The duration is measured from the block stood on (getOnPos), the message from the player's block.
    let stood_on = block_of([player[0], player[1] - 1e-5, player[2]]);
    let until = host.millis() + duration_ms(distance_sq(pos, stood_on));
    let dimension = host.dimension();
    let line = message(pos, dimension, distance_sq(pos, block_of(player)).sqrt() as i32);
    with(|s| {
        s.highlights.retain(|h| h.dimension != dimension || h.pos != pos || h.side != side);
        s.highlights.push(Highlight { dimension: dimension.to_owned(), pos, side, until });
        s.message = Some(line);
    });
}

pub(super) fn tick(host: &mut dyn ClientHost) {
    if let Some(line) = with(|s| s.message.take()) {
        let _ = host.set_overlay_message(line, false);
    }
}

/// The whole block, or the part's 12×12×2 plate on its side, as minimum and maximum corners.
fn bounds(pos: Pos, side: Option<u8>) -> [[f64; 3]; 2] {
    let (mut min, mut max) = ([0.0; 3], [16.0; 3]);
    if let Some(side) = side {
        // Sides run down, up, north, south, west, east: the axis y, z, x and the far face when odd.
        let axis = [1, 2, 0][usize::from(side / 2) % 3];
        (min, max) = ([2.0; 3], [14.0; 3]);
        (min[axis], max[axis]) = if side % 2 == 0 { (0.0, 2.0) } else { (14.0, 16.0) };
    }
    let world = |c: [f64; 3]| std::array::from_fn(|i| f64::from(pos[i]) + c[i] / 16.0);
    [world(min), world(max)]
}

fn edges([a, b]: [[f64; 3]; 2]) -> [WorldLine; 12] {
    let corner = |n: usize| std::array::from_fn(|i| if n >> i & 1 == 0 { a[i] } else { b[i] });
    const EDGES: [(usize, usize); 12] =
        [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    EDGES.map(|(from, to)| WorldLine::new(corner(from), corner(to), RED, 2.0, WorldDepth::ThroughWalls))
}

fn lit(millis: u64) -> bool {
    (millis / BLINK_MS) & 1 == 1
}

pub(super) fn draw(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let now = host.millis();
    let lines: Vec<WorldLine> = with(|s| {
        s.highlights.retain(|h| now < h.until);
        if s.highlights.is_empty() || !lit(now) {
            return Vec::new();
        }
        let dimension = host.dimension();
        s.highlights.iter().filter(|h| h.dimension == dimension).flat_map(|h| edges(bounds(h.pos, h.side))).collect()
    });
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_clamps_the_squared_distance_to_1_and_30() {
        assert_eq!(duration_ms(0.0), 600);
        assert_eq!(duration_ms(1.0), 600);
        assert_eq!(duration_ms(5.0), 3_000);
        assert_eq!(duration_ms(30.0), 18_000);
        assert_eq!(duration_ms(10_000.0), 18_000);
    }

    #[test]
    fn it_blinks_every_half_second() {
        assert!(!lit(0) && !lit(499) && lit(500) && lit(999) && !lit(1000));
    }

    #[test]
    fn a_part_plate_turns_to_its_side() {
        let plate = |side| bounds([0, 0, 0], Some(side)).map(|c| c.map(|v| (v * 16.0) as i32));
        assert_eq!(plate(0), [[2, 0, 2], [14, 2, 14]]);
        assert_eq!(plate(1), [[2, 14, 2], [14, 16, 14]]);
        assert_eq!(plate(2), [[2, 2, 0], [14, 14, 2]]);
        assert_eq!(plate(3), [[2, 2, 14], [14, 14, 16]]);
        assert_eq!(plate(4), [[0, 2, 2], [2, 14, 14]]);
        assert_eq!(plate(5), [[14, 2, 2], [16, 14, 14]]);
        assert_eq!(bounds([-4, 70, 9], None), [[-4.0, 70.0, 9.0], [-3.0, 71.0, 10.0]]);
    }

    #[test]
    fn a_box_is_drawn_as_its_twelve_axis_edges() {
        let lines = edges([[0.0; 3], [1.0; 3]]);
        for (i, line) in lines.iter().enumerate() {
            assert_eq!((0..3).filter(|&a| line.from[a] != line.to[a]).count(), 1);
            assert!(!lines[..i].iter().any(|o| o.from == line.from && o.to == line.to));
            assert_eq!((line.color, line.depth), (RED, WorldDepth::ThroughWalls));
        }
    }
}
