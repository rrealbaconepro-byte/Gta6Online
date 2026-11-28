//! Dedicated server configuration.

use std::net::SocketAddr;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_addr: SocketAddr,
    pub tick_rate: u16,
    pub max_players: usize,
    /// Spatial interest radius in world units (meters). `0.0` disables AoI filtering (global sync).
    pub interest_radius: f32,
    pub client_timeout: Duration,
    pub motd: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0:7777".parse().expect("valid default socket addr"),
            tick_rate: 30,
            max_players: 64,
            interest_radius: 500.0,
            client_timeout: Duration::from_secs(15),
            motd: "Welcome to GTA 6 Online (G6MP Dedicated Server)".to_owned(),
        }
    }
}
