//! A server with online players and no game, and process isolation for tests over resettable statics.

use mod_api::prelude::{ConfigHost, EntityPositionBackend, PlayersHost};
use mod_api::*;
use std::sync::{Arc, Mutex};

pub(crate) const OVERWORLD: &str = "minecraft:overworld";
pub(crate) const NETHER: &str = "minecraft:the_nether";

pub(crate) struct StubHost {
    pub(crate) dimension: &'static str,
    players: Vec<(u128, [f64; 3])>,
    looked_up: Mutex<Vec<u128>>,
}

impl StubHost {
    pub(crate) fn new(dimension: &'static str) -> Self {
        Self { dimension, players: Vec::new(), looked_up: Mutex::default() }
    }

    pub(crate) fn stand(&mut self, uuid: u128, at: [f64; 3]) {
        match self.players.iter_mut().find(|(p, _)| *p == uuid) {
            Some(player) => player.1 = at,
            None => self.players.push((uuid, at)),
        }
    }

    /// The players asked for since the last call, which is who a menu sync addressed.
    pub(crate) fn take_looked_up(&self) -> Vec<u128> {
        std::mem::take(&mut self.looked_up.lock().unwrap())
    }
}

fn entity_ref(index: usize) -> EntityRef {
    EntityRef::new(WorldEpoch::new(1), index as u32)
}

impl Host for StubHost {
    fn backend(&self) -> Option<BackendRef<'_>> {
        Some(mod_api::__private::backend_ref(self))
    }
}
impl ConfigHost for StubHost {
    fn dimension(&self) -> &'static str {
        self.dimension
    }
}
impl PlayersHost for StubHost {
    fn player(&self, uuid: u128) -> Option<PlayerRef> {
        self.looked_up.lock().unwrap().push(uuid);
        let index = self.players.iter().position(|(p, _)| *p == uuid)?;
        Some(mod_api::__private::game::player_ref(entity_ref(index), uuid))
    }
}
mod_api::impl_host_areas!(StubHost, except(config, players));
impl ServerHost for StubHost {}
mod_api::impl_server_host_areas!(StubHost);

impl Backend for StubHost {}
impl EntityPositionBackend for StubHost {
    fn entity_position(&self, entity: EntityRef) -> Option<[f64; 3]> {
        self.players.iter().enumerate().find(|(i, _)| entity_ref(*i) == entity).map(|(_, (_, at))| *at)
    }
}
mod_api::impl_backend_areas!(StubHost, except(entity_position));

/// A play payload's connection: the sender is the connection's player, never one named in the bytes.
struct Connection<'a> {
    sender: u128,
    host: &'a mut StubHost,
}

impl IPayloadContext for Connection<'_> {
    fn player(&self) -> Result<PlayerRef, PayloadContextError> {
        Ok(mod_api::__private::game::player_ref(entity_ref(usize::MAX), self.sender))
    }
    fn flow(&self) -> PayloadDirection {
        PayloadDirection::ToServer
    }
    fn protocol(&self) -> PayloadProtocol {
        PayloadProtocol::Play
    }
    fn connection_type(&self) -> ConnectionType {
        ConnectionType::Sunrise
    }
    fn server_host(&mut self) -> Result<&mut dyn ServerHost, PayloadContextError> {
        Ok(self.host)
    }
    fn client_host(&mut self) -> Result<&mut dyn ClientHost, PayloadContextError> {
        unreachable!("a server handler asked for the client")
    }
    fn reply(&mut self, _: &PayloadId, _: PayloadBytes) -> Result<PayloadAccepted, PayloadSendError> {
        unreachable!("no handler under test replies")
    }
    fn check_payload_token(&self, _: &PayloadToken) -> Result<(), PayloadSendError> {
        unreachable!("no handler under test is typed")
    }
    fn send_to(&mut self, _: &[PlayerRef], _: &PayloadId, _: PayloadBytes) -> Result<u32, PayloadSendError> {
        unreachable!("no handler under test broadcasts")
    }
    fn finish_configuration_task(&mut self, _: &Identifier) -> Result<(), ConfigurationTaskError> {
        unreachable!("play only")
    }
    fn disconnect(&mut self, _: Text) {
        unreachable!("no handler under test disconnects")
    }
    fn enqueue_work(&mut self, _: Arc<dyn PayloadWork>) -> Result<PayloadWorkStatus, PayloadContextError> {
        unreachable!("handlers under test run on the main thread")
    }
}

pub(crate) fn deliver(handler: &dyn IPayloadHandler, host: &mut StubHost, sender: u128, bytes: &[u8]) {
    handler.handle(PayloadBytes(bytes.to_vec()), &mut Connection { sender, host }).expect("the payload is accepted or ignored");
}

/// Runs `body` alone in a fresh copy of this test binary, for statics that other tests reset or assert empty.
pub(crate) fn isolated(module: &str, name: &str, body: fn()) {
    let test = format!("{}::{name}", module.split_once("::").expect("a module below the crate root").1);
    if std::env::var("AE2_ISOLATED_TEST").as_deref() == Ok(test.as_str()) {
        return body();
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test.as_str(), "--exact", "--nocapture"])
        .env("AE2_ISOLATED_TEST", &test)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    // "1 passed" rejects a filter that matched nothing.
    assert!(out.status.success() && stdout.contains("1 passed"), "{test}:\n{stdout}\n{}", String::from_utf8_lossy(&out.stderr));
}
