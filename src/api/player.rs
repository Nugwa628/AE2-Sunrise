//! The global hooks an addon hears through AE2 (docs/addon-api.md §14): AE2's own `impl Hooks for Mod` forwards each
//! to every registered listener, in registration order.
//!
//! Mirrors: NeoForge's `PlayerTickEvent.Pre`, `ClientTickEvent.Post`, `MovementInputUpdateEvent`,
//! `ItemAttributeModifierEvent`, `LivingEvent.LivingJumpEvent`, `LivingFallEvent`, `LivingIncomingDamageEvent`,
//! `LivingDamageEvent.Pre`, `LivingBreatheEvent`, `PlayerEvent.BreakSpeed`, `EntityRenderersEvent.AddLayers` and
//! `RegisterClientExtensionsEvent` (items).

use mod_api::{
    ClientHost, HitHost, Host, HostSide, ItemAttributeModifierEvent, LivingBreatheEvent, LivingDamagePreEvent,
    LivingFallEvent, LivingIncomingDamageEvent, LivingJumpPowerEvent, LivingTravelEvent, LoopContext,
    MovementInputUpdateEvent, PlayerBreakSpeedEvent, PlayerRef, RegisterClientItemExtensionsEvent, RegisterEntityLayersEvent, ServerHost,
};
use std::any::Any;
use std::sync::RwLock;

/// Every method defaults to doing nothing. A listener that sets `cancelled` on a cancellable event ends it: the
/// listeners after it are not asked. `travel`, `jump_power` and `fall` run for every living entity.
pub trait PlayerHooks: Any + Send + Sync {
    /// Both sides, before the player's body tick (before travel and jump of the same tick).
    fn player_tick_pre(&self, _host: HostSide, _player: PlayerRef) {}
    fn client_tick(&self, _host: &mut dyn ClientHost) {}
    fn movement_input(&self, _host: &dyn ClientHost, _event: &mut MovementInputUpdateEvent<'_>) {}
    /// A pure function of the stack: the game asks a worn stack again only when it changes.
    fn attribute_modifiers(&self, _event: &mut ItemAttributeModifierEvent<'_>) {}
    fn travel(&self, _cx: &dyn LoopContext, _event: &mut LivingTravelEvent<'_>) {}
    fn jump_power(&self, _cx: &dyn LoopContext, _event: &mut LivingJumpPowerEvent<'_>) {}
    fn fall(&self, _cx: &dyn LoopContext, _event: &mut LivingFallEvent<'_>) {}
    fn incoming_damage(&self, _host: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) {}
    fn damage_pre(&self, _host: &mut dyn HitHost, _event: &mut LivingDamagePreEvent<'_>) {}
    fn breathe(&self, _host: &mut dyn ServerHost, _event: &mut LivingBreatheEvent) {}
    fn break_speed(&self, _host: &dyn Host, _event: &mut PlayerBreakSpeedEvent) {}
    fn entity_layers(&self, _event: &mut RegisterEntityLayersEvent<'_>) {}
    /// Client, at resource load: attaches `ClientItemExtensions` providers (worn models, textures, tints) to items.
    fn client_item_extensions(&self, _event: &mut RegisterClientItemExtensionsEvent<'_>) {}
}

static HOOKS: RwLock<Vec<&'static dyn PlayerHooks>> = RwLock::new(Vec::new());

/// Registering the same listener twice keeps one.
pub fn register_player_hooks(hooks: &'static dyn PlayerHooks) {
    add(&mut HOOKS.write().unwrap_or_else(|e| e.into_inner()), hooks);
}

fn type_of(hooks: &dyn PlayerHooks) -> std::any::TypeId {
    let any: &dyn Any = hooks;
    any.type_id()
}

/// The type too: two unit structs may share an address.
fn add(list: &mut Vec<&'static dyn PlayerHooks>, hooks: &'static dyn PlayerHooks) {
    if !list.iter().any(|h| std::ptr::addr_eq(*h, hooks) && type_of(*h) == type_of(hooks)) {
        list.push(hooks);
    }
}

fn listeners() -> Vec<&'static dyn PlayerHooks> {
    HOOKS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn fan_out<E: ?Sized>(
    hooks: &[&'static dyn PlayerHooks],
    event: &mut E,
    cancelled: impl Fn(&E) -> bool,
    mut call: impl FnMut(&dyn PlayerHooks, &mut E),
) {
    for h in hooks {
        if cancelled(event) {
            return;
        }
        call(*h, event);
    }
}

fn dispatch<E: ?Sized>(event: &mut E, call: impl FnMut(&dyn PlayerHooks, &mut E)) {
    fan_out(&listeners(), event, |_| false, call);
}

pub(crate) fn dispatch_player_tick_pre(mut host: HostSide, player: PlayerRef) {
    for h in listeners() {
        h.player_tick_pre(host.reborrow(), player);
    }
}

pub(crate) fn dispatch_client_tick(host: &mut dyn ClientHost) {
    for h in listeners() {
        h.client_tick(host);
    }
}

pub(crate) fn dispatch_movement_input(host: &dyn ClientHost, event: &mut MovementInputUpdateEvent<'_>) {
    dispatch(event, |h, e| h.movement_input(host, e));
}

pub(crate) fn dispatch_attribute_modifiers(event: &mut ItemAttributeModifierEvent<'_>) {
    dispatch(event, |h, e| h.attribute_modifiers(e));
}

pub(crate) fn dispatch_travel(cx: &dyn LoopContext, event: &mut LivingTravelEvent<'_>) {
    fan_out(&listeners(), event, |e| e.cancelled, |h, e| h.travel(cx, e));
}

pub(crate) fn dispatch_jump_power(cx: &dyn LoopContext, event: &mut LivingJumpPowerEvent<'_>) {
    dispatch(event, |h, e| h.jump_power(cx, e));
}

pub(crate) fn dispatch_fall(cx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) {
    fan_out(&listeners(), event, |e| e.cancelled, |h, e| h.fall(cx, e));
}

pub(crate) fn dispatch_incoming_damage(host: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) {
    fan_out(&listeners(), event, |e| e.cancelled, |h, e| h.incoming_damage(host, e));
}

pub(crate) fn dispatch_damage_pre(host: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
    dispatch(event, |h, e| h.damage_pre(host, e));
}

pub(crate) fn dispatch_breathe(host: &mut dyn ServerHost, event: &mut LivingBreatheEvent) {
    dispatch(event, |h, e| h.breathe(host, e));
}

pub(crate) fn dispatch_break_speed(host: &dyn Host, event: &mut PlayerBreakSpeedEvent) {
    fan_out(&listeners(), event, |e| e.cancelled, |h, e| h.break_speed(host, e));
}

pub(crate) fn dispatch_entity_layers(event: &mut RegisterEntityLayersEvent<'_>) {
    dispatch(event, |h, e| h.entity_layers(e));
}

pub(crate) fn dispatch_client_item_extensions(event: &mut RegisterClientItemExtensionsEvent<'_>) {
    dispatch(event, |h, e| h.client_item_extensions(e));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct First;
    impl PlayerHooks for First {}
    struct Second;
    impl PlayerHooks for Second {}

    #[derive(Default)]
    struct Event {
        heard: Vec<std::any::TypeId>,
        cancelled: bool,
    }

    fn run(hooks: &[&'static dyn PlayerHooks], cancel_at_once: bool) -> Event {
        let mut event = Event::default();
        fan_out(hooks, &mut event, |e| e.cancelled, |h, e| {
            e.heard.push(type_of(h));
            e.cancelled = cancel_at_once;
        });
        event
    }

    #[test]
    fn an_empty_registry_leaves_the_event_alone() {
        let event = run(&[], true);
        assert!(event.heard.is_empty() && !event.cancelled);
    }

    #[test]
    fn two_listeners_run_in_order_and_a_cancel_ends_it() {
        let mut list: Vec<&'static dyn PlayerHooks> = Vec::new();
        add(&mut list, &First);
        add(&mut list, &Second);
        add(&mut list, &First);
        assert_eq!(list.len(), 2);
        assert_eq!(run(&list, false).heard, [type_of(&First), type_of(&Second)]);
        assert_eq!(run(&list, true).heard, [type_of(&First)]);
    }
}
