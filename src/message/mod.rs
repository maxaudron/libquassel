pub mod handshake;
mod signalproxy;

pub use handshake::features::Feature;

pub use signalproxy::*;

use crate::{message::handshake::HandshakeMessage, serialize::Serialize};

#[derive(Debug, Clone, libquassel_derive::From)]
pub enum QuasselMessage {
    SignalProxy(Message),
    Handshake(HandshakeMessage),
}

impl Serialize for QuasselMessage {
    fn serialize(&self) -> Result<Vec<u8>, crate::ProtocolError> {
        match self {
            QuasselMessage::SignalProxy(message) => Serialize::serialize(message),
            QuasselMessage::Handshake(message) => crate::HandshakeSerialize::serialize(message),
        }
    }
}
