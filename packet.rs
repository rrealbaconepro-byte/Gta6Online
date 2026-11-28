//! Packet framing, headers, and client/server message definitions.

use crate::codec::{
    CodecError, Reader, Result, Writer, MAX_NICKNAME_LEN, MAX_SNAPSHOT_PLAYERS,
    MAX_SNAPSHOT_VEHICLES, MAX_TEXT_LEN,
};
use crate::types::{EntityId, PlayerId, PlayerSnapshot, PlayerState, Vec3, VehicleState};

/// 4-byte wire magic identifying G6MP datagrams.
pub const PROTOCOL_MAGIC: [u8; 4] = *b"G6MP";
/// Current wire protocol version.
pub const PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketHeader {
    pub version: u16,
    pub sequence: u32,
    pub ack: u32,
    pub ack_bits: u32,
}

impl Default for PacketHeader {
    fn default() -> Self {
        Self {
            version: PROTOCOL_VERSION,
            sequence: 0,
            ack: 0,
            ack_bits: 0,
        }
    }
}

impl PacketHeader {
    pub fn new(sequence: u32, ack: u32, ack_bits: u32) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            sequence,
            ack,
            ack_bits,
        }
    }

    fn encode(&self, w: &mut Writer) {
        w.write_bytes(&PROTOCOL_MAGIC);
        w.write_u16(self.version);
        w.write_u32(self.sequence);
        w.write_u32(self.ack);
        w.write_u32(self.ack_bits);
    }

    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let magic_bytes = r.read_bytes(4)?;
        let magic = [magic_bytes[0], magic_bytes[1], magic_bytes[2], magic_bytes[3]];
        if magic != PROTOCOL_MAGIC {
            return Err(CodecError::InvalidMagic(magic));
        }
        let version = r.read_u16()?;
        if version != PROTOCOL_VERSION {
            return Err(CodecError::UnsupportedVersion(version));
        }
        Ok(Self {
            version,
            sequence: r.read_u32()?,
            ack: r.read_u32()?,
            ack_bits: r.read_u32()?,
        })
    }
}

/// Packets sent from a client to the dedicated server.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientPacket {
    ConnectRequest {
        nickname: String,
        client_version: u16,
    },
    Disconnect {
        reason: String,
    },
    Heartbeat {
        client_time_ms: u64,
    },
    PlayerStateUpdate {
        client_tick: u32,
        state: PlayerState,
    },
    ChatMessage {
        text: String,
    },
    SpawnVehicleRequest {
        model_hash: u32,
        position: Vec3,
        yaw: f32,
    },
}

/// Packets sent from the dedicated server to a client.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerPacket {
    ConnectAccepted {
        player_id: PlayerId,
        tick_rate: u16,
        motd: String,
        server_time_ms: u64,
    },
    ConnectRejected {
        reason: String,
    },
    HeartbeatAck {
        client_time_ms: u64,
        server_time_ms: u64,
    },
    PlayerJoined {
        player_id: PlayerId,
        nickname: String,
        state: PlayerState,
    },
    PlayerLeft {
        player_id: PlayerId,
        reason: String,
    },
    WorldSnapshot {
        server_tick: u32,
        players: Vec<PlayerSnapshot>,
        vehicles: Vec<VehicleState>,
    },
    ChatBroadcast {
        /// `0` indicates a system/server message.
        sender_id: PlayerId,
        sender_name: String,
        text: String,
    },
    VehicleSpawned {
        entity_id: EntityId,
        vehicle: VehicleState,
    },
}

mod client_tag {
    pub const CONNECT_REQUEST: u8 = 0x01;
    pub const DISCONNECT: u8 = 0x02;
    pub const HEARTBEAT: u8 = 0x03;
    pub const PLAYER_STATE_UPDATE: u8 = 0x04;
    pub const CHAT_MESSAGE: u8 = 0x05;
    pub const SPAWN_VEHICLE_REQUEST: u8 = 0x06;
}

mod server_tag {
    pub const CONNECT_ACCEPTED: u8 = 0x81;
    pub const CONNECT_REJECTED: u8 = 0x82;
    pub const HEARTBEAT_ACK: u8 = 0x83;
    pub const PLAYER_JOINED: u8 = 0x84;
    pub const PLAYER_LEFT: u8 = 0x85;
    pub const WORLD_SNAPSHOT: u8 = 0x86;
    pub const CHAT_BROADCAST: u8 = 0x87;
    pub const VEHICLE_SPAWNED: u8 = 0x88;
}

impl ClientPacket {
    pub fn encode(&self, header: PacketHeader) -> Result<Vec<u8>> {
        let mut w = Writer::with_capacity(128);
        header.encode(&mut w);
        match self {
            Self::ConnectRequest {
                nickname,
                client_version,
            } => {
                w.write_u8(client_tag::CONNECT_REQUEST);
                w.write_str(nickname, "nickname", MAX_NICKNAME_LEN)?;
                w.write_u16(*client_version);
            }
            Self::Disconnect { reason } => {
                w.write_u8(client_tag::DISCONNECT);
                w.write_str(reason, "reason", MAX_TEXT_LEN)?;
            }
            Self::Heartbeat { client_time_ms } => {
                w.write_u8(client_tag::HEARTBEAT);
                w.write_u64(*client_time_ms);
            }
            Self::PlayerStateUpdate { client_tick, state } => {
                w.write_u8(client_tag::PLAYER_STATE_UPDATE);
                w.write_u32(*client_tick);
                state.encode(&mut w);
            }
            Self::ChatMessage { text } => {
                w.write_u8(client_tag::CHAT_MESSAGE);
                w.write_str(text, "text", MAX_TEXT_LEN)?;
            }
            Self::SpawnVehicleRequest {
                model_hash,
                position,
                yaw,
            } => {
                w.write_u8(client_tag::SPAWN_VEHICLE_REQUEST);
                w.write_u32(*model_hash);
                position.encode(&mut w);
                w.write_f32(*yaw);
            }
        }
        w.finish()
    }

    pub fn decode(buf: &[u8]) -> Result<(PacketHeader, Self)> {
        let mut r = Reader::new(buf);
        let header = PacketHeader::decode(&mut r)?;
        let tag = r.read_u8()?;
        let packet = match tag {
            client_tag::CONNECT_REQUEST => Self::ConnectRequest {
                nickname: r.read_str("nickname", MAX_NICKNAME_LEN)?,
                client_version: r.read_u16()?,
            },
            client_tag::DISCONNECT => Self::Disconnect {
                reason: r.read_str("reason", MAX_TEXT_LEN)?,
            },
            client_tag::HEARTBEAT => Self::Heartbeat {
                client_time_ms: r.read_u64()?,
            },
            client_tag::PLAYER_STATE_UPDATE => Self::PlayerStateUpdate {
                client_tick: r.read_u32()?,
                state: PlayerState::decode(&mut r)?,
            },
            client_tag::CHAT_MESSAGE => Self::ChatMessage {
                text: r.read_str("text", MAX_TEXT_LEN)?,
            },
            client_tag::SPAWN_VEHICLE_REQUEST => Self::SpawnVehicleRequest {
                model_hash: r.read_u32()?,
                position: Vec3::decode(&mut r)?,
                yaw: r.read_f32()?,
            },
            other => return Err(CodecError::UnknownPacketType(other)),
        };
        Ok((header, packet))
    }
}

impl ServerPacket {
    pub fn encode(&self, header: PacketHeader) -> Result<Vec<u8>> {
        let mut w = Writer::with_capacity(256);
        header.encode(&mut w);
        match self {
            Self::ConnectAccepted {
                player_id,
                tick_rate,
                motd,
                server_time_ms,
            } => {
                w.write_u8(server_tag::CONNECT_ACCEPTED);
                w.write_u32(*player_id);
                w.write_u16(*tick_rate);
                w.write_str(motd, "motd", MAX_TEXT_LEN)?;
                w.write_u64(*server_time_ms);
            }
            Self::ConnectRejected { reason } => {
                w.write_u8(server_tag::CONNECT_REJECTED);
                w.write_str(reason, "reason", MAX_TEXT_LEN)?;
            }
            Self::HeartbeatAck {
                client_time_ms,
                server_time_ms,
            } => {
                w.write_u8(server_tag::HEARTBEAT_ACK);
                w.write_u64(*client_time_ms);
                w.write_u64(*server_time_ms);
            }
            Self::PlayerJoined {
                player_id,
                nickname,
                state,
            } => {
                w.write_u8(server_tag::PLAYER_JOINED);
                w.write_u32(*player_id);
                w.write_str(nickname, "nickname", MAX_NICKNAME_LEN)?;
                state.encode(&mut w);
            }
            Self::PlayerLeft { player_id, reason } => {
                w.write_u8(server_tag::PLAYER_LEFT);
                w.write_u32(*player_id);
                w.write_str(reason, "reason", MAX_TEXT_LEN)?;
            }
            Self::WorldSnapshot {
                server_tick,
                players,
                vehicles,
            } => {
                if players.len() > MAX_SNAPSHOT_PLAYERS {
                    return Err(CodecError::LengthLimitExceeded {
                        field: "players",
                        len: players.len(),
                        max: MAX_SNAPSHOT_PLAYERS,
                    });
                }
                if vehicles.len() > MAX_SNAPSHOT_VEHICLES {
                    return Err(CodecError::LengthLimitExceeded {
                        field: "vehicles",
                        len: vehicles.len(),
                        max: MAX_SNAPSHOT_VEHICLES,
                    });
                }
                w.write_u8(server_tag::WORLD_SNAPSHOT);
                w.write_u32(*server_tick);
                w.write_u16(players.len() as u16);
                for p in players {
                    p.encode(&mut w)?;
                }
                w.write_u16(vehicles.len() as u16);
                for v in vehicles {
                    v.encode(&mut w);
                }
            }
            Self::ChatBroadcast {
                sender_id,
                sender_name,
                text,
            } => {
                w.write_u8(server_tag::CHAT_BROADCAST);
                w.write_u32(*sender_id);
                w.write_str(sender_name, "sender_name", MAX_NICKNAME_LEN)?;
                w.write_str(text, "text", MAX_TEXT_LEN)?;
            }
            Self::VehicleSpawned { entity_id, vehicle } => {
                w.write_u8(server_tag::VEHICLE_SPAWNED);
                w.write_u32(*entity_id);
                vehicle.encode(&mut w);
            }
        }
        w.finish()
    }

    pub fn decode(buf: &[u8]) -> Result<(PacketHeader, Self)> {
        let mut r = Reader::new(buf);
        let header = PacketHeader::decode(&mut r)?;
        let tag = r.read_u8()?;
        let packet = match tag {
            server_tag::CONNECT_ACCEPTED => Self::ConnectAccepted {
                player_id: r.read_u32()?,
                tick_rate: r.read_u16()?,
                motd: r.read_str("motd", MAX_TEXT_LEN)?,
                server_time_ms: r.read_u64()?,
            },
            server_tag::CONNECT_REJECTED => Self::ConnectRejected {
                reason: r.read_str("reason", MAX_TEXT_LEN)?,
            },
            server_tag::HEARTBEAT_ACK => Self::HeartbeatAck {
                client_time_ms: r.read_u64()?,
                server_time_ms: r.read_u64()?,
            },
            server_tag::PLAYER_JOINED => Self::PlayerJoined {
                player_id: r.read_u32()?,
                nickname: r.read_str("nickname", MAX_NICKNAME_LEN)?,
                state: PlayerState::decode(&mut r)?,
            },
            server_tag::PLAYER_LEFT => Self::PlayerLeft {
                player_id: r.read_u32()?,
                reason: r.read_str("reason", MAX_TEXT_LEN)?,
            },
            server_tag::WORLD_SNAPSHOT => {
                let server_tick = r.read_u32()?;
                let player_count = r.read_u16()? as usize;
                if player_count > MAX_SNAPSHOT_PLAYERS {
                    return Err(CodecError::LengthLimitExceeded {
                        field: "players",
                        len: player_count,
                        max: MAX_SNAPSHOT_PLAYERS,
                    });
                }
                let mut players = Vec::with_capacity(player_count);
                for _ in 0..player_count {
                    players.push(PlayerSnapshot::decode(&mut r)?);
                }
                let vehicle_count = r.read_u16()? as usize;
                if vehicle_count > MAX_SNAPSHOT_VEHICLES {
                    return Err(CodecError::LengthLimitExceeded {
                        field: "vehicles",
                        len: vehicle_count,
                        max: MAX_SNAPSHOT_VEHICLES,
                    });
                }
                let mut vehicles = Vec::with_capacity(vehicle_count);
                for _ in 0..vehicle_count {
                    vehicles.push(VehicleState::decode(&mut r)?);
                }
                Self::WorldSnapshot {
                    server_tick,
                    players,
                    vehicles,
                }
            }
            server_tag::CHAT_BROADCAST => Self::ChatBroadcast {
                sender_id: r.read_u32()?,
                sender_name: r.read_str("sender_name", MAX_NICKNAME_LEN)?,
                text: r.read_str("text", MAX_TEXT_LEN)?,
            },
            server_tag::VEHICLE_SPAWNED => Self::VehicleSpawned {
                entity_id: r.read_u32()?,
                vehicle: VehicleState::decode(&mut r)?,
            },
            other => return Err(CodecError::UnknownPacketType(other)),
        };
        Ok((header, packet))
    }
}
