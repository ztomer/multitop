//! SSH stream protocol: packet framing, agent bootstrap, and connection.

mod frame;
mod prod;
mod resize;

#[cfg(test)]
#[path = "stream_tests.rs"]
mod stream_tests;

pub use prod::{
    bootstrap, connect, describe_failure, framing_lost, interpret_packet, next_packet, note,
    read_handshake, spawn_failure, Bootstrap, Handshake, PacketStream, MAX_STDERR_LINES,
};
pub use resize::await_output;
