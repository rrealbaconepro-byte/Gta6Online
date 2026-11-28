//! Shared world, player, and vehicle state types.

use crate::codec::{Reader, Result, Writer, MAX_NICKNAME_LEN};

pub type PlayerId = u32;
pub type EntityId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn distance_sq(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        dx * dx + dy * dy + dz * dz
    }

    pub fn distance(self, other: Self) -> f32 {
        self.distance_sq(other).sqrt()
    }

    pub(crate) fn encode(&self, w: &mut Writer) {
        w.write_f32(self.x);
        w.write_f32(self.y);
        w.write_f32(self.z);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            x: r.read_f32()?,
            y: r.read_f32()?,
            z: r.read_f32()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rotation {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl Rotation {
    pub const fn new(yaw: f32, pitch: f32, roll: f32) -> Self {
        Self { yaw, pitch, roll }
    }

    pub(crate) fn encode(&self, w: &mut Writer) {
        w.write_f32(self.yaw);
        w.write_f32(self.pitch);
        w.write_f32(self.roll);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            yaw: r.read_f32()?,
            pitch: r.read_f32()?,
            roll: r.read_f32()?,
        })
    }
}

/// Bitflags describing player movement / action state.
pub mod player_flags {
    pub const ON_FOOT: u16 = 1 << 0;
    pub const IN_VEHICLE: u16 = 1 << 1;
    pub const SPRINTING: u16 = 1 << 2;
    pub const AIMING: u16 = 1 << 3;
    pub const SHOOTING: u16 = 1 << 4;
    pub const CROUCHING: u16 = 1 << 5;
    pub const DEAD: u16 = 1 << 6;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Rotation,
    pub health: u16,
    pub armor: u16,
    pub weapon_hash: u32,
    pub flags: u16,
    /// `0` when on foot, otherwise the `EntityId` of the vehicle.
    pub vehicle_id: EntityId,
    /// Seat index (`0` = driver, `1..` = passengers).
    pub seat_index: u8,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 0.0, 10.0),
            velocity: Vec3::default(),
            rotation: Rotation::default(),
            health: 200,
            armor: 0,
            weapon_hash: 0,
            flags: player_flags::ON_FOOT,
            vehicle_id: 0,
            seat_index: 0,
        }
    }
}

impl PlayerState {
    pub(crate) fn encode(&self, w: &mut Writer) {
        self.position.encode(w);
        self.velocity.encode(w);
        self.rotation.encode(w);
        w.write_u16(self.health);
        w.write_u16(self.armor);
        w.write_u32(self.weapon_hash);
        w.write_u16(self.flags);
        w.write_u32(self.vehicle_id);
        w.write_u8(self.seat_index);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            position: Vec3::decode(r)?,
            velocity: Vec3::decode(r)?,
            rotation: Rotation::decode(r)?,
            health: r.read_u16()?,
            armor: r.read_u16()?,
            weapon_hash: r.read_u32()?,
            flags: r.read_u16()?,
            vehicle_id: r.read_u32()?,
            seat_index: r.read_u8()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub player_id: PlayerId,
    pub nickname: String,
    pub state: PlayerState,
}

impl PlayerSnapshot {
    pub(crate) fn encode(&self, w: &mut Writer) -> Result<()> {
        w.write_u32(self.player_id);
        w.write_str(&self.nickname, "nickname", MAX_NICKNAME_LEN)?;
        self.state.encode(w);
        Ok(())
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            player_id: r.read_u32()?,
            nickname: r.read_str("nickname", MAX_NICKNAME_LEN)?,
            state: PlayerState::decode(r)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleState {
    pub entity_id: EntityId,
    pub model_hash: u32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Rotation,
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    /// `0` when unoccupied.
    pub driver_id: PlayerId,
}

impl VehicleState {
    pub(crate) fn encode(&self, w: &mut Writer) {
        w.write_u32(self.entity_id);
        w.write_u32(self.model_hash);
        self.position.encode(w);
        self.velocity.encode(w);
        self.rotation.encode(w);
        w.write_f32(self.steering);
        w.write_f32(self.throttle);
        w.write_f32(self.brake);
        w.write_u32(self.driver_id);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            entity_id: r.read_u32()?,
            model_hash: r.read_u32()?,
            position: Vec3::decode(r)?,
            velocity: Vec3::decode(r)?,
            rotation: Rotation::decode(r)?,
            steering: r.read_f32()?,
            throttle: r.read_f32()?,
            brake: r.read_f32()?,
            driver_id: r.read_u32()?,
        })
    }
}
