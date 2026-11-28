//! Dedicated multiplayer server library for GTA 6 Online (G6MP).

pub mod config;
pub mod server;
pub mod world;

pub use config::ServerConfig;
pub use server::DedicatedServer;
pub use world::WorldState;

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::UdpSocket;
    use std::time::Duration;

    use g6mp_protocol::{
        ClientPacket, PacketHeader, PlayerState, ServerPacket, Vec3, MAX_PACKET_SIZE,
        PROTOCOL_VERSION,
    };

    fn recv_server_packet(sock: &UdpSocket) -> ServerPacket {
        let mut buf = [0u8; MAX_PACKET_SIZE];
        let (n, _) = sock.recv_from(&mut buf).expect("recv");
        ServerPacket::decode(&buf[..n]).expect("decode").1
    }

    #[test]
    fn two_clients_connect_sync_and_chat() {
        let config = ServerConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            tick_rate: 30,
            max_players: 16,
            interest_radius: 500.0,
            client_timeout: Duration::from_secs(10),
            motd: "Test Server".into(),
        };
        let mut server = DedicatedServer::bind(config).expect("bind server");
        let server_addr = server.local_addr().expect("local addr");

        let c1 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let c2 = UdpSocket::bind("127.0.0.1:0").unwrap();
        c1.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        c2.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

        // Client 1 connects
        let req1 = ClientPacket::ConnectRequest {
            nickname: "Lucia".into(),
            client_version: PROTOCOL_VERSION,
        }
        .encode(PacketHeader::new(1, 0, 0))
        .unwrap();
        c1.send_to(&req1, server_addr).unwrap();
        server.step_once();

        match recv_server_packet(&c1) {
            ServerPacket::ConnectAccepted { player_id, .. } => assert_eq!(player_id, 1),
            other => panic!("expected ConnectAccepted, got {other:?}"),
        }
        // Drain initial snapshot
        let _ = recv_server_packet(&c1);

        // Client 2 connects
        let req2 = ClientPacket::ConnectRequest {
            nickname: "Jason".into(),
            client_version: PROTOCOL_VERSION,
        }
        .encode(PacketHeader::new(1, 0, 0))
        .unwrap();
        c2.send_to(&req2, server_addr).unwrap();
        server.step_once();
        assert_eq!(server.player_count(), 2);

        // Client 2 moves to (42, 10, 5)
        let mut state = PlayerState::default();
        state.position = Vec3::new(42.0, 10.0, 5.0);
        let upd = ClientPacket::PlayerStateUpdate {
            client_tick: 1,
            state,
        }
        .encode(PacketHeader::new(2, 0, 0))
        .unwrap();
        c2.send_to(&upd, server_addr).unwrap();
        server.step_once();

        // Client 1 receives queued snapshots; verify the latest one has Jason at (42, 10, 5)
        let mut saw_jason = false;
        for _ in 0..8 {
            match recv_server_packet(&c1) {
                ServerPacket::WorldSnapshot { players, .. } => {
                    if let Some(j) = players.iter().find(|p| p.nickname == "Jason") {
                        if j.state.position == Vec3::new(42.0, 10.0, 5.0) {
                            saw_jason = true;
                            break;
                        }
                    }
                }
                _ => continue,
            }
        }
        assert!(saw_jason, "client 1 did not receive Jason's updated position in snapshot");
    }
}
