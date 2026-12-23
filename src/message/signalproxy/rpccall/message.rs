use crate::primitive::{BufferInfo, Message, Variant};

use super::{Direction, RpcCall, RpcCallType};

/// Called when a new IRC message has been received, and the client should display or store it.
#[derive(Clone, Debug, std::cmp::PartialEq)]
pub struct DisplayMessage {
    pub message: Message,
}

impl RpcCallType for DisplayMessage {
    const NAME: &str = "2displayMsg(Message)";
    const DIRECTION: Direction = Direction::ServerToClient;

    fn to_network(&self) -> Result<Vec<crate::primitive::Variant>, crate::ProtocolError> {
        Ok(vec![
            Variant::ByteArray(Self::NAME.to_string()),
            self.message.clone().into(),
        ])
    }

    fn from_network(
        size: usize,
        input: &mut crate::primitive::VariantList,
    ) -> Result<(usize, RpcCall), crate::ProtocolError>
    where
        Self: Sized,
    {
        Ok((
            size,
            RpcCall::DisplayMessage(DisplayMessage {
                message: input.remove(0).try_into()?,
            }),
        ))
    }
}

/// Status message for an IRC network to be shown in the client’s status bar (if available).
#[derive(Clone, Debug, std::cmp::PartialEq)]
pub struct DisplayStatusMessage {
    pub network: String,
    pub message: String,
}

impl RpcCallType for DisplayStatusMessage {
    const NAME: &str = "2displayStatusMsg(QString,QString)";
    const DIRECTION: Direction = Direction::ServerToClient;

    fn to_network(&self) -> Result<Vec<crate::primitive::Variant>, crate::ProtocolError> {
        Ok(vec![
            Variant::ByteArray(Self::NAME.to_string()),
            self.network.clone().into(),
            self.message.clone().into(),
        ])
    }

    fn from_network(
        size: usize,
        input: &mut crate::primitive::VariantList,
    ) -> Result<(usize, RpcCall), crate::ProtocolError>
    where
        Self: Sized,
    {
        Ok((
            size,
            DisplayStatusMessage {
                network: input.remove(0).try_into()?,
                message: input.remove(0).try_into()?,
            }
            .into(),
        ))
    }
}

#[derive(Clone, Debug, std::cmp::PartialEq)]
pub struct SendInput {
    pub buffer: BufferInfo,
    pub message: String,
}

impl RpcCallType for SendInput {
    const NAME: &str = "2sendInput(BufferInfo,QString)";
    const DIRECTION: Direction = Direction::ClientToServer;

    fn to_network(&self) -> Result<Vec<Variant>, crate::ProtocolError> {
        Ok(vec![
            Variant::ByteArray(Self::NAME.to_string()),
            self.buffer.clone().into(),
            self.message.clone().into(),
        ])
    }

    fn from_network(
        size: usize,
        input: &mut crate::primitive::VariantList,
    ) -> Result<(usize, RpcCall), crate::ProtocolError>
    where
        Self: Sized,
    {
        Ok((
            size,
            Self {
                buffer: input.remove(0).try_into()?,
                message: input.remove(0).try_into()?,
            }
            .into(),
        ))
    }
}
