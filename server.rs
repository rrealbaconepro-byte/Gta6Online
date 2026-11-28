//! Non-blocking UDP dedicated server loop and packet handler.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use g6mp_protocol::{
    ClientPacket, PacketHeader, PlayerId, ServerPacket, Vec3, MAX_NICKNAME_LEN, MAX_PACKET_SIZE,
    PROTOCOL_VERSION,
};

use crate::config::ServerConfig;
use crate::world::WorldState;

pub struct DedicatedServer {
    config: ServerConfig,
    socket: UdpSocket,
    world: WorldState,
    started_at: Instant,
    tick: u32,
    recv_buf: [u8; MAX_PACKET_SIZE + 64],
}

impl DedicatedServer {
    pub fn bind(config: ServerConfig) -> io::Result<Self> {
        let socket = UdpSocket::bind(config.bind_addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            config,
            socket,
            world: WorldState::new(),
            started_at: Instant::now(),
            tick: 0,
            recv_buf: [0u8; MAX_PACKET_SIZE + 64],
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    pub fn player_count(&self) -> usize {
        self.world.player_count()
    }

    pub fn current_tick(&self) -> u32 {
        self.tick
    }

    fn server_time_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }

    /// Run the fixed-timestep server loop until `running` becomes `false`.
    pub fn run(&mut self, running: Arc<AtomicBool>) -> io::Result<()> {
        let tick_rate = self.config.tick_rate.max(1) as u64;
        let tick_duration = Duration::from_micros(1_000_000 / tick_rate);
        let mut next_tick = Instant::now();

        println!(
            "[server] listening on udp://{} (tick_rate={}Hz, max_players={}, interest_radius={:.0}m)",
            self.local_addr()?,
            self.config.tick_rate,
            self.config.max_players,
            self.config.interest_radius,
        );

        while running.load(Ordering::Relaxed) {
            self.drain_incoming();

            let now = Instant::now();
            if now >= next_tick {
                self.step_simulation(now);
                next_tick += tick_duration;
                if next_tick + tick_duration < now {
                    next_tick = now + tick_duration;
                }
            } else {
                let wait = (next_tick - now).min(Duration::from_millis(2));
                std::thread::sleep(wait);
            }
        }

        println!("[server] shutting down cleanly");
        Ok(())
    }

    /// Process all pending incoming UDP datagrams and advance one simulation tick.
    pub fn step_once(&mut self) {
        self.drain_incoming();
        self.step_simulation(Instant::now());
    }

    fn drain_incoming(&mut self) {
        loop {
            match self.socket.recv_from(&mut self.recv_buf) {
                Ok((len, src)) => {
                    let data = self.recv_buf[..len].to_vec();
                    self.handle_datagram(src, &data);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
                Err(e) => {
                    eprintln!("[server] recv_from error: {e}");
                    break;
                }
            }
        }
    }

    fn handle_datagram(&mut self, src: SocketAddr, data: &[u8]) {
        let (header, packet) = match ClientPacket::decode(data) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!("[server] dropped invalid packet from {src}: {err}");
                return;
            }
        };

        let now = Instant::now();
        if let Some(player) = self.world.player_by_addr_mut(&src) {
            player.last_heard = now;
            player.last_client_seq = header.sequence;
        }

        match packet {
            ClientPacket::ConnectRequest {
                nickname,
                client_version,
            } => self.handle_connect(src, nickname, client_version, now),
            ClientPacket::Disconnect { reason } => self.handle_disconnect(src, reason),
            ClientPacket::Heartbeat { client_time_ms } => {
                self.handle_heartbeat(src, client_time_ms);
            }
            ClientPacket::PlayerStateUpdate { state, .. } => {
                if let Some(player) = self.world.player_by_addr_mut(&src) {
                    player.state = state;
                }
            }
            ClientPacket::ChatMessage { text } => self.handle_chat(src, text),
            ClientPacket::SpawnVehicleRequest {
                model_hash,
                position,
                yaw,
            } => self.handle_spawn_vehicle(src, model_hash, position, yaw),
        }
    }

    fn handle_connect(
        &mut self,
        src: SocketAddr,
        nickname: String,
        client_version: u16,
        now: Instant,
    ) {
        if client_version != PROTOCOL_VERSION {
            self.send_unconnected(
                src,
                &ServerPacket::ConnectRejected {
                    reason: format!(
                        "protocol version mismatch (client={client_version}, server={PROTOCOL_VERSION})"
                    ),
                },
            );
            return;
        }

        let clean_name = nickname.trim();
        if clean_name.is_empty() || clean_name.len() > MAX_NICKNAME_LEN {
            self.send_unconnected(
                src,
                &ServerPacket::ConnectRejected {
                    reason: "invalid nickname".to_owned(),
                },
            );
            return;
        }

        // Re-sending ConnectRequest from an already connected endpoint re-acknowledges it.
        if let Some(&existing_id) = self.world.addr_to_id.get(&src) {
            let motd = self.config.motd.clone();
            let tick_rate = self.config.tick_rate;
            let server_time_ms = self.server_time_ms();
            self.send_to_player(
                existing_id,
                &ServerPacket::ConnectAccepted {
                    player_id: existing_id,
                    tick_rate,
                    motd,
                    server_time_ms,
                },
            );
            return;
        }

        if self.world.player_count() >= self.config.max_players {
            self.send_unconnected(
                src,
                &ServerPacket::ConnectRejected {
                    reason: "server is full".to_owned(),
                },
            );
            return;
        }

        let (player_id, player_name, initial_state) = {
            let p = self.world.add_player(src, clean_name.to_owned(), now);
            (p.id, p.nickname.clone(), p.state)
        };

        println!(
            "[server] player #{player_id} '{player_name}' connected from {src} ({}/{})",
            self.world.player_count(),
            self.config.max_players
        );

        let accepted = ServerPacket::ConnectAccepted {
            player_id,
            tick_rate: self.config.tick_rate,
            motd: self.config.motd.clone(),
            server_time_ms: self.server_time_ms(),
        };
        self.send_to_player(player_id, &accepted);

        // Notify existing players about the newcomer, and inform the newcomer about existing players.
        let existing_players: Vec<_> = self
            .world
            .players_by_id
            .values()
            .filter(|p| p.id != player_id)
            .map(|p| (p.id, p.nickname.clone(), p.state))
            .collect();

        let joined_pkt = ServerPacket::PlayerJoined {
            player_id,
            nickname: player_name,
            state: initial_state,
        };
        for (other_id, other_name, other_state) in existing_players {
            self.send_to_player(other_id, &joined_pkt);
            self.send_to_player(
                player_id,
                &ServerPacket::PlayerJoined {
                    player_id: other_id,
                    nickname: other_name,
                    state: other_state,
                },
            );
        }
    }

    fn handle_disconnect(&mut self, src: SocketAddr, reason: String) {
        if let Some(player) = self.world.remove_player_by_addr(&src) {
            println!(
                "[server] player #{} '{}' disconnected ({reason})",
                player.id, player.nickname
            );
            self.broadcast(
                &ServerPacket::PlayerLeft {
                    player_id: player.id,
                    reason,
                },
                None,
            );
        }
    }

    fn handle_heartbeat(&mut self, src: SocketAddr, client_time_ms: u64) {
        if let Some(&player_id) = self.world.addr_to_id.get(&src) {
            let pkt = ServerPacket::HeartbeatAck {
                client_time_ms,
                server_time_ms: self.server_time_ms(),
            };
            self.send_to_player(player_id, &pkt);
        }
    }

    fn handle_chat(&mut self, src: SocketAddr, text: String) {
        let Some(&sender_id) = self.world.addr_to_id.get(&src) else {
            return;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }

        if let Some(cmd) = trimmed.strip_prefix('/') {
            self.handle_command(sender_id, cmd);
            return;
        }

        let sender_name = self
            .world
            .players_by_id
            .get(&sender_id)
            .map(|p| p.nickname.clone())
            .unwrap_or_else(|| format!("Player#{sender_id}"));

        println!("[chat] {sender_name}: {trimmed}");
        self.broadcast(
            &ServerPacket::ChatBroadcast {
                sender_id,
                sender_name,
                text: trimmed.to_owned(),
            },
            None,
        );
    }

    fn handle_command(&mut self, player_id: PlayerId, cmd_line: &str) {
        let mut parts = cmd_line.split_whitespace();
        let cmd = parts.next().unwrap_or("");
        match cmd {
            "who" => {
                let mut names: Vec<String> = self
                    .world
                    .players_by_id
                    .values()
                    .map(|p| format!("{} (#{})", p.nickname, p.id))
                    .collect();
                names.sort();
                self.send_system_chat(
                    player_id,
                    format!("Online ({}): {}", names.len(), names.join(", ")),
                );
            }
            "tp" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok());
                let y = parts.next().and_then(|s| s.parse::<f32>().ok());
                let z = parts.next().and_then(|s| s.parse::<f32>().ok());
                if let (Some(x), Some(y), Some(z)) = (x, y, z) {
                    if let Some(p) = self.world.players_by_id.get_mut(&player_id) {
                        p.state.position = Vec3::new(x, y, z);
                    }
                    self.send_system_chat(
                        player_id,
                        format!("Teleported to ({x:.1}, {y:.1}, {z:.1})"),
                    );
                } else {
                    self.send_system_chat(player_id, "Usage: /tp <x> <y> <z>".to_owned());
                }
            }
            "help" => {
                self.send_system_chat(
                    player_id,
                    "Commands: /who, /tp <x> <y> <z>, /help".to_owned(),
                );
            }
            _ => {
                self.send_system_chat(
                    player_id,
                    format!("Unknown command '/{cmd}'. Type /help."),
                );
            }
        }
    }

    fn handle_spawn_vehicle(
        &mut self,
        src: SocketAddr,
        model_hash: u32,
        position: Vec3,
        yaw: f32,
    ) {
        if !self.world.addr_to_id.contains_key(&src) {
            return;
        }
        let vehicle = self.world.spawn_vehicle(model_hash, position, yaw);
        println!(
            "[server] spawned vehicle #{} (model=0x{:08x}) at ({:.1}, {:.1}, {:.1})",
            vehicle.entity_id, vehicle.model_hash, position.x, position.y, position.z
        );
        self.broadcast(
            &ServerPacket::VehicleSpawned {
                entity_id: vehicle.entity_id,
                vehicle,
            },
            None,
        );
    }

    fn step_simulation(&mut self, now: Instant) {
        self.tick = self.tick.wrapping_add(1);

        // 1. Evict timed-out players.
        let timed_out = self.world.find_timed_out(now, self.config.client_timeout);
        for id in timed_out {
            if let Some(player) = self.world.remove_player_by_id(id) {
                println!(
                    "[server] player #{} '{}' timed out",
                    player.id, player.nickname
                );
                self.broadcast(
                    &ServerPacket::PlayerLeft {
                        player_id: player.id,
                        reason: "timeout".to_owned(),
                    },
                    None,
                );
            }
        }

        // 2. Broadcast per-player interest-filtered world snapshots.
        let player_ids: Vec<PlayerId> = self.world.players_by_id.keys().copied().collect();
        for id in player_ids {
            let (players, vehicles) = self
                .world
                .build_interest_snapshot(id, self.config.interest_radius);
            let snapshot = ServerPacket::WorldSnapshot {
                server_tick: self.tick,
                players,
                vehicles,
            };
            self.send_to_player(id, &snapshot);
        }
    }

    fn send_system_chat(&mut self, player_id: PlayerId, text: String) {
        self.send_to_player(
            player_id,
            &ServerPacket::ChatBroadcast {
                sender_id: 0,
                sender_name: "Server".to_owned(),
                text,
            },
        );
    }

    fn send_to_player(&mut self, player_id: PlayerId, packet: &ServerPacket) {
        let Some(player) = self.world.players_by_id.get_mut(&player_id) else {
            return;
        };
        let header = PacketHeader::new(player.next_seq(), player.last_client_seq, 0);
        let addr = player.addr;
        match packet.encode(header) {
            Ok(bytes) => {
                let _ = self.socket.send_to(&bytes, addr);
            }
            Err(err) => {
                eprintln!("[server] failed to encode packet for player #{player_id}: {err}");
            }
        }
    }

    fn send_unconnected(&self, addr: SocketAddr, packet: &ServerPacket) {
        let header = PacketHeader::default();
        if let Ok(bytes) = packet.encode(header) {
            let _ = self.socket.send_to(&bytes, addr);
        }
    }

    fn broadcast(&mut self, packet: &ServerPacket, exclude: Option<PlayerId>) {
        let ids: Vec<PlayerId> = self
            .world
            .players_by_id
            .keys()
            .copied()
            .filter(|id| Some(*id) != exclude)
            .collect();
        for id in ids {
            self.send_to_player(id, packet);
        }
    }
}
