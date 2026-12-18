//! Block orientation from placement: AE2's `OrientationStrategies.facing()` (front back at the placer) and `full()`
//! (facing plus spin), and the reading of a placed block's `facing`.

use mod_api::{BlockState, Direction, Host, LevelHost, LevelRef, PlacementSource, StateForPlacementEvent};

type V = [i32; 3];

fn normal(d: Direction) -> V {
    d.normal()
}

fn direction(v: V) -> Direction {
    Direction::ALL.into_iter().find(|d| d.normal() == v).unwrap_or(Direction::North)
}

fn neg(v: V) -> V {
    [-v[0], -v[1], -v[2]]
}

/// The placer's look as a yaw and pitch: a player's own; a directional placement (a dispenser) looks along its
/// direction, its horizontal direction north when that is up or down.
fn placer_look(source: &PlacementSource) -> (f32, f32) {
    match source {
        PlacementSource::Player { yaw, pitch, .. } => (*yaw, *pitch),
        PlacementSource::Directional { direction } => match direction {
            Direction::Down => (180.0, 90.0),
            Direction::Up => (180.0, -90.0),
            Direction::North => (180.0, 0.0),
            Direction::South => (0.0, 0.0),
            Direction::West => (90.0, 0.0),
            Direction::East => (-90.0, 0.0),
        },
        #[allow(unreachable_patterns)]
        _ => (0.0, 0.0),
    }
}

/// `Direction.fromYRot`: the horizontal way a player at `yaw` looks.
fn horizontal_looking(yaw: f32) -> V {
    match ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => [0, 0, 1],
        1 => [-1, 0, 0],
        2 => [0, 0, -1],
        _ => [1, 0, 0],
    }
}

/// `BlockPlaceContext.getNearestLookingDirection`.
fn nearest_looking(yaw: f32, pitch: f32) -> V {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let v = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
    let axis = (0..3).max_by(|a, b| v[*a].abs().total_cmp(&v[*b].abs())).unwrap_or(2);
    let mut d = [0; 3];
    d[axis] = if v[axis] < 0.0 { -1 } else { 1 };
    d
}

/// Where the top of a block's model points at `facing` and `spin` (the blockstate's `z` turn about the front, then
/// its `x` and `y` turns).
fn spin_up(facing: V, spin: u8) -> V {
    let [x, y, z] = [[0, 1, 0], [1, 0, 0], [0, -1, 0], [-1, 0, 0]][usize::from(spin % 4)];
    match facing {
        [0, 0, 1] => [-x, y, -z],
        [-1, 0, 0] => [z, y, -x],
        [1, 0, 0] => [-z, y, x],
        [0, 1, 0] => [x, -z, y],
        [0, -1, 0] => [x, z, -y],
        _ => [x, y, z],
    }
}

fn spin_for(facing: V, up: V) -> Option<u8> {
    (0..4).find(|s| spin_up(facing, *s) == up)
}

/// `RelativeSide.TOP` of a block at `facing` and `spin`.
pub(crate) fn top(facing: Direction, spin: u8) -> Direction {
    direction(spin_up(normal(facing), spin))
}

/// `OrientationStrategies.facing()`: the front back at the placer (up or down when placed looking that way).
pub(crate) fn facing(source: &PlacementSource) -> Direction {
    let (yaw, pitch) = placer_look(source);
    direction(neg(nearest_looking(yaw, pitch)))
}

/// `OrientationStrategies.full()`: `facing()` plus the spin that puts the top toward the placer when the front is up
/// or down, else the top up.
pub(crate) fn full(source: &PlacementSource) -> (Direction, u8) {
    let (yaw, pitch) = placer_look(source);
    let front = neg(nearest_looking(yaw, pitch));
    let up = if front[1] != 0 { horizontal_looking(yaw) } else { [0, 1, 0] };
    (direction(front), spin_for(front, up).unwrap_or(0))
}

/// `OrientationStrategies.horizontalFacing()`: the front back at the placer, never up or down.
pub(crate) fn horizontal(source: &PlacementSource) -> Direction {
    direction(neg(horizontal_looking(placer_look(source).0)))
}

/// The state for a block with a horizontal `facing` property, placed as `source` places it.
pub(crate) fn placement_horizontal(level: &dyn LevelHost, event: &StateForPlacementEvent<'_>) -> Option<BlockState> {
    level.state_with_property(event.state, "facing", name(horizontal(&event.context.source)))
}

/// The state for a block with a `facing` property, placed as `source` places it.
pub(crate) fn placement_facing(level: &dyn LevelHost, event: &StateForPlacementEvent<'_>) -> Option<BlockState> {
    level.state_with_property(event.state, "facing", name(facing(&event.context.source)))
}

/// The state for a block with `facing` and `spin` properties.
pub(crate) fn placement_full(level: &dyn LevelHost, event: &StateForPlacementEvent<'_>) -> Option<BlockState> {
    let (front, spin) = full(&event.context.source);
    let state = level.state_with_property(event.state, "facing", name(front))?;
    level.state_with_property(state, "spin", &spin.to_string())
}

/// A direction's name as the blockstates spell it.
pub(crate) fn name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// The direction a `facing` property names.
pub(crate) fn from_name(s: &str) -> Option<Direction> {
    Direction::ALL.into_iter().find(|d| name(*d) == s)
}

/// The `facing` of the block at `pos`; north when it has none, as an unset property reads.
pub(crate) fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Direction {
    level.block_property(host, pos, "facing").and_then(from_name).unwrap_or(Direction::North)
}

/// The `spin` of the block at `pos`; 0 when it has none.
pub(crate) fn spin_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> u8 {
    level.block_property(host, pos, "spin").and_then(|s| s.parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(yaw: f32, pitch: f32) -> PlacementSource {
        PlacementSource::Player { yaw, pitch, sneaking: false }
    }

    #[test]
    fn facing_is_back_at_the_placer() {
        let from = |yaw: f32| facing(&player(yaw, 0.0));
        assert_eq!([0.0, 90.0, 180.0, 270.0].map(from), [Direction::North, Direction::East, Direction::South, Direction::West]);
        assert_eq!(facing(&player(0.0, 90.0)), Direction::Up);
        assert_eq!(facing(&player(0.0, -90.0)), Direction::Down);
        assert_eq!(facing(&PlacementSource::Directional { direction: Direction::North }), Direction::South);
    }

    #[test]
    fn horizontal_stays_level_however_steeply_the_placer_looks() {
        let from = |yaw: f32| horizontal(&player(yaw, 90.0));
        assert_eq!([0.0, 90.0, 180.0, 270.0].map(from), [Direction::North, Direction::East, Direction::South, Direction::West]);
    }

    #[test]
    fn full_spins_a_vertical_front_toward_the_placer() {
        assert_eq!(full(&player(0.0, 0.0)), (Direction::North, 0));
        let (front, spin) = full(&player(0.0, 90.0));
        assert_eq!(front, Direction::Up);
        assert_eq!(spin_up(normal(front), spin), [0, 0, 1]);
        let (front, spin) = full(&player(90.0, -90.0));
        assert_eq!(front, Direction::Down);
        assert_eq!(spin_up(normal(front), spin), [-1, 0, 0]);
    }

    #[test]
    fn every_spin_of_every_front_has_its_own_top() {
        for d in Direction::ALL {
            let tops: Vec<V> = (0..4).map(|s| spin_up(normal(d), s)).collect();
            for (s, up) in tops.iter().enumerate() {
                assert_eq!(spin_for(normal(d), *up), Some(s as u8));
                assert_eq!(up.iter().zip(normal(d)).map(|(a, b)| a * b).sum::<i32>(), 0, "{d:?} top is square to the front");
            }
        }
    }

    #[test]
    fn names_round_trip() {
        for d in Direction::ALL {
            assert_eq!(from_name(name(d)), Some(d));
        }
        assert_eq!(from_name("all"), None);
    }
}
