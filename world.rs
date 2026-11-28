//! Authoritative server world state: players, vehicles, and spatial interest management.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use g6mp_protocol::{
    EntityId, PlayerId, PlayerSnapshot, PlayerState, Rotation, Vec3, VehicleState,
};

#[derive(Debug, Clone)]
pub struct ConnectedPlayer {
    pub id: PlayerId,
    pub addr: SocketAddr,
    pub nickname: String,
    pub state: PlayerState,
    pub last_heard: Instant,
    pub last_client_seq: u32,
    pub next_server_seq: u32,
}

impl ConnectedPlayer {
    pub fn next_seq(&mut self) -> u32 {
        let s = self.next_server_seq;
        self.next_server_seq = self.next_server_seq.wrapping_add(1);
        s
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        PlayerSnapshot {
            player_id: self.id,
            nickname: self.nickname.clone(),
            state: self.state,
        }
    }
}

pub struct WorldState {
    next_player_id: PlayerId,
    next_entity_id: EntityId,
    pub players_by_id: HashMap<PlayerId, ConnectedPlayer>,
    pub addr_to_id: HashMap<SocketAddr, PlayerId>,
    pub vehicles: HashMap<EntityId, VehicleState>,
}

impl Default for WorldState {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldState {
    pub fn new() -> Self {
        Self {
            next_player_id: 1,
            next_entity_id: 1000,
            players_by_id: HashMap::new(),
            addr_to_id: HashMap::new(),
            vehicles: HashMap::new(),
        }
    }

    pub fn player_count(&self) -> usize {
        self.players_by_id.len()
    }

    pub fn add_player(
        &mut self,
        addr: SocketAddr,
        nickname: String,
        now: Instant,
    ) -> &ConnectedPlayer {
        let id = self.next_player_id;
        self.next_player_id += 1;

        let player = ConnectedPlayer {
            id,
            addr,
            nickname,
            state: PlayerState::default(),
            last_heard: now,
            last_client_seq: 0,
            next_server_seq: 1,
        };
        self.addr_to_id.insert(addr, id);
        self.players_by_id.insert(id, player);
        self.players_by_id.get(&id).expect("just inserted")
    }

    pub fn remove_player_by_id(&mut self, id: PlayerId) -> Option<ConnectedPlayer> {
        let player = self.players_by_id.remove(&id)?;
        self.addr_to_id.remove(&player.addr);
        Some(player)
    }

    pub fn remove_player_by_addr(&mut self, addr: &SocketAddr) -> Option<ConnectedPlayer> {
        let id = self.addr_to_id.remove(addr)?;
        self.players_by_id.remove(&id)
    }

    pub fn player_by_addr_mut(&mut self, addr: &SocketAddr) -> Option<&mut ConnectedPlayer> {
        let id = *self.addr_to_id.get(addr)?;
        self.players_by_id.get_mut(&id)
    }

    pub fn spawn_vehicle(
        &mut self,
        model_hash: u32,
        position: Vec3,
        yaw: f32,
    ) -> VehicleState {
        let entity_id = self.next_entity_id;
        self.next_entity_id += 1;

        let vehicle = VehicleState {
            entity_id,
            model_hash,
            position,
            velocity: Vec3::default(),
            rotation: Rotation::new(yaw, 0.0, 0.0),
            steering: 0.0,
            throttle: 0.0,
            brake: 0.0,
            driver_id: 0,
        };
        self.vehicles.insert(entity_id, vehicle);
        vehicle
    }

    /// Collect players and vehicles visible to `observer_id` within `interest_radius`.
    /// If `interest_radius <= 0.0`, all remote players and vehicles are returned.
    pub fn build_interest_snapshot(
        &self,
        observer_id: PlayerId,
        interest_radius: f32,
    ) -> (Vec<PlayerSnapshot>, Vec<VehicleState>) {
        let Some(observer) = self.players_by_id.get(&observer_id) else {
            return (Vec::new(), Vec::new());
        };
        let origin = observer.state.position;
        let use_radius = interest_radius > 0.0;
        let radius_sq = interest_radius * interest_radius;

        let mut nearby_players: Vec<(f32, PlayerSnapshot)> = self
            .players_by_id
            .values()
            .filter(|p| p.id != observer_id)
            .filter_map(|p| {
                let d2 = origin.distance_sq(p.state.position);
                if !use_radius || d2 <= radius_sq {
                    Some((d2, p.snapshot()))
                } else {
                    None
                }
            })
            .collect();
        nearby_players.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut nearby_vehicles: Vec<(f32, VehicleState)> = self
            .vehicles
            .values()
            .filter_map(|v| {
                let d2 = origin.distance_sq(v.position);
                if !use_radius || d2 <= radius_sq {
                    Some((d2, *v))
                } else {
                    None
                }
            })
            .collect();
        nearby_vehicles.sort_by(|a, b| a.0.total_cmp(&b.0));

        let players = nearby_players.into_iter().take(16).map(|(_, p)| p).collect();
        let vehicles = nearby_vehicles
            .into_iter()
            .take(16)
            .map(|(_, v)| v)
            .collect();
        (players, vehicles)
    }

    /// Return IDs of players who have not sent any packet within `timeout`.
    pub fn find_timed_out(&self, now: Instant, timeout: Duration) -> Vec<PlayerId> {
        self.players_by_id
            .values()
            .filter(|p| now.saturating_duration_since(p.last_heard) > timeout)
            .map(|p| p.id)
            .collect()
    }
}
