//! The highlight button: a blinking red box through walls around the linked end, and its position on the action bar.

use super::logic::distance;
use crate::api::Pos;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, ScreenView, Text, WorldDepth, WorldDrawContext, WorldLine};
use std::sync::Mutex;

const BLINK_MS: u64 = 500;
const RED: u32 = 0xFFFF_0000;

struct Highlight {
    dimension: String,
    pos: Pos,
    until: u64,
}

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
    with(|s| *s = State { highlights: Vec::new(), message: None });
}

fn block_of(at: [f64; 3]) -> Pos {
    at.map(|c| c.floor() as i32)
}

fn duration_ms(distance: f64) -> u64 {
    (600.0 * (distance * distance).clamp(1.0, 30.0)) as u64
}

fn message(pos: Pos, dimension: &str, blocks: i32) -> Text {
    let colored = |text: String, color: &str| {
        let mut style = TextStyle::default();
        style.color = Some(color.to_owned());
        Text::literal(text).with_style(style)
    };
    Text::translate_with_fallback(
        "chat.wireless.highlight",
        "The wireless connector is now highlighted at: %s, Dim: %s (%s blocks away)",
        vec![
            colored(format!("[{}, {}, {}]", pos[0], pos[1], pos[2]), "green"),
            colored(dimension.to_owned(), "aqua"),
            Text::literal(blocks.to_string()),
        ],
    )
}

pub(super) fn show(host: &dyn ClientHost, pos: Pos) {
    let Some(player) = host.local_player().and_then(|p| p.entity().position(host)) else { return };
    let away = distance(pos, block_of(player));
    let until = host.millis() + duration_ms(away);
    let dimension = host.dimension();
    let line = message(pos, dimension, away as i32);
    with(|s| {
        s.highlights.retain(|h| h.dimension != dimension || h.pos != pos);
        s.highlights.push(Highlight { dimension: dimension.to_owned(), pos, until });
        s.message = Some(line);
    });
}

pub(super) fn tick(host: &mut dyn ClientHost) {
    if let Some(line) = with(|s| s.message.take()) {
        let _ = host.set_overlay_message(line, false);
    }
}

pub(super) fn no_key(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, _key: &str) -> bool {
    false
}

pub(super) fn no_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, _ch: char) -> bool {
    false
}

/// The block's twelve edges.
fn edges(pos: Pos) -> [WorldLine; 12] {
    let corner = |n: usize| std::array::from_fn(|i| f64::from(pos[i]) + f64::from((n >> i & 1) as u8));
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
        s.highlights.iter().filter(|h| h.dimension == dimension).flat_map(|h| edges(h.pos)).collect()
    });
    if !lines.is_empty() {
        let _ = draw.lines(&lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_by_the_squared_distance_between_1_and_30_and_blinks() {
        assert_eq!(duration_ms(0.0), 600);
        assert_eq!(duration_ms(2.0), 2_400);
        assert_eq!(duration_ms(500.0), 18_000);
        assert!(!lit(0) && lit(500) && !lit(1000));
    }

    #[test]
    fn the_box_is_the_blocks_twelve_axis_edges() {
        let lines = edges([-4, 70, 9]);
        for line in &lines {
            assert_eq!((0..3).filter(|&a| line.from[a] != line.to[a]).count(), 1);
        }
        assert_eq!(lines[0].from, [-4.0, 70.0, 9.0]);
        assert_eq!(lines[11].to, [-3.0, 71.0, 10.0]);
    }
}
