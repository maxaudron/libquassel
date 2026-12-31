use crate::{
    error::{MsgProxyError, ProtocolError},
    primitive::VariantList,
    serialize::{Deserialize, Serialize},
};

use libquassel_derive::From;
use rpccall::RpcCall;

use tracing::debug;
use num_derive::{FromPrimitive, ToPrimitive};

mod class;
mod heartbeat;
mod initdata;
mod initrequest;
pub mod objects;
pub mod rpccall;
mod syncmessage;

pub mod translation;
pub use translation::*;

pub use class::*;
pub use heartbeat::*;
pub use initdata::*;
pub use initrequest::*;
pub use syncmessage::*;

use once_cell::sync::OnceCell;

use crate::error::Result;

pub static MSG_PROXY: OnceCell<MsgProxy> = OnceCell::new();

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct MsgProxy {
    sender: flume::Sender<Message>,
    receiver: flume::Receiver<Message>,
}

pub type MsgProxyReceiver = flume::Receiver<Message>;

/// SyncProxy is used to have the library internals send [SyncMessage] and [RpcCall] messages to a
/// handler of your choice.
///
/// You get a crossbeam channel with type [Message] and can then hand these messages to your
/// network loop for serialization and submission.
impl MsgProxy {
    /// Initialize the global SYNC_PROXY object and return the receiver end for the [Message] channel
    pub fn init(cap: usize) -> Result<flume::Receiver<Message>> {
        let (sender, receiver) = flume::bounded(cap);

        MSG_PROXY
            .set(MsgProxy {
                sender,
                receiver: receiver.clone(),
            })
            .map_err(|_| MsgProxyError::AlreadyInitialized)?;

        Ok(receiver)
    }

    /// Send a SyncMessage
    fn sync(
        &self,
        class_name: Class,
        object_name: Option<impl ToString>,
        function: &str,
        params: VariantList,
    ) -> Result<()> {
        let object_name = if let Some(object_name) = object_name {
            object_name.to_string()
        } else {
            "".to_string()
        };

        let msg = SyncMessage {
            class_name,
            object_name,
            slot_name: function.to_string(),
            params,
        };

        debug!("submitting SyncMessage {:#?}", msg);
        self.sender
            .send(msg.into())
            .map_err(MsgProxyError::ChannelError)?;

        Ok(())
    }

    /// Send an RpcCall
    fn rpc(&self, msg: RpcCall) -> Result<()> {
        debug!("submitting RpcCall {:#?}", msg);
        self.sender
            .send(msg.into())
            .map_err(MsgProxyError::ChannelError)?;

        Ok(())
    }

    pub fn send(&self, msg: Message) -> Result<()> {
        self.sender.send(msg)
            .map_err(MsgProxyError::ChannelError)?;
        Ok(())
    }
}

/// A base Syncable Object
///
/// Provides default implementations for sending SyncMessages and
/// RpcCalls so you usually only have to set the CLASS const.
///
/// If the object name has to be set implement the object_name() method.
pub trait Syncable {
    /// The Class of the object as transmitted in the SyncMessage
    const CLASS: Class;

    /// Send a SyncMessage.
    fn send_sync(&self, function: &str, params: VariantList) -> Result<()> {
        crate::message::signalproxy::MSG_PROXY
            .get()
            .ok_or(MsgProxyError::NotInitialized)?
            .sync(Self::CLASS, self.object_name(), function, params)
    }

    /// Send a RpcCall
    fn send_rpc(&self, msg: RpcCall) -> Result<()> {
        crate::message::signalproxy::MSG_PROXY
            .get()
            .ok_or(MsgProxyError::NotInitialized)?
            .rpc(msg)
    }

    fn object_name(&self) -> Option<impl ToString> {
        None::<&str>
    }

    fn init(&mut self, data: Self)
    where
        Self: Sized,
    {
        *self = data
    }
}

/// Methods for a Stateful Syncable object to process messages received by a client.
#[cfg(feature = "server")]
#[cfg_attr(docsrs, doc(cfg(feature = "server")))]
pub trait StatefulSyncableServer: Syncable + translation::NetworkMap
where
    crate::primitive::Variant: From<<Self as translation::NetworkMap>::Item>,
{
    fn sync(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        match msg.slot_name.as_str() {
            "requestUpdate" => {
                StatefulSyncableServer::request_update(
                    self,
                    msg.params.pop().ok_or(ProtocolError::WrongVariant)?.try_into()?,
                )?;
                Ok(())
            }
            _ => StatefulSyncableServer::sync_custom(self, msg),
        }
    }

    #[allow(unused_mut)]
    fn sync_custom(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        #[allow(clippy::match_single_binding)]
        match msg.slot_name.as_str() {
            _ => Ok(()),
        }
    }

    /// Client -> Server: Update the whole object with received data
    fn update(&mut self) -> Result<()>
    where
        Self: Sized,
    {
        self.send_sync("update", vec![self.to_network_map()?.into()])
    }

    /// Server -> Client: Update the whole object with received data
    fn request_update(&mut self, mut param: <Self as translation::NetworkMap>::Item) -> Result<()>
    where
        Self: Sized,
    {
        *self = Self::from_network_map(&mut param)?;
        Ok(())
    }
}

/// Methods for a Stateful Syncable object to process messages received by a server.
#[cfg(feature = "client")]
#[cfg_attr(docsrs, doc(cfg(feature = "client")))]
pub trait StatefulSyncableClient: Syncable + translation::NetworkMap {
    fn sync(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        match msg.slot_name.as_str() {
            "update" => {
                StatefulSyncableClient::update(
                    self,
                    msg.params.pop().ok_or(ProtocolError::WrongVariant)?.try_into()?,
                )?;
                Ok(())
            }
            _ => StatefulSyncableClient::sync_custom(self, msg),
        }
    }

    #[allow(unused_mut)]
    fn sync_custom(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        #[allow(clippy::match_single_binding)]
        match msg.slot_name.as_str() {
            _ => Ok(()),
        }
    }

    /// Client -> Server: Update the whole object with received data
    fn update(&mut self, mut param: <Self as translation::NetworkMap>::Item) -> Result<()>
    where
        Self: Sized,
    {
        *self = Self::from_network_map(&mut param)?;
        Ok(())
    }

    /// Server -> Client: Update the whole object with received data
    fn request_update(&mut self) -> Result<()>
    where
        Self: Sized,
    {
        self.send_sync("requestUpdate", vec![self.to_network_map()?.into()])
    }
}

#[derive(Clone, Debug, std::cmp::PartialEq, From)]
pub enum Message {
    /// Bidirectional
    SyncMessage(Box<SyncMessage>),
    /// Bidirectional
    RpcCall(Box<RpcCall>),
    InitRequest(Box<InitRequest>),
    InitData(Box<InitData>),
    /// Bidirectional
    HeartBeat(Box<HeartBeat>),
    /// Bidirectional
    HeartBeatReply(Box<HeartBeatReply>),
}

impl From<SyncMessage> for Message {
    fn from(value: SyncMessage) -> Self {
        Self::SyncMessage(Box::new(value))
    }
}

impl From<RpcCall> for Message {
    fn from(value: RpcCall) -> Self {
        Self::RpcCall(Box::new(value))
    }
}

impl From<InitRequest> for Message {
    fn from(value: InitRequest) -> Self {
        Self::InitRequest(Box::new(value))
    }
}

impl From<InitData> for Message {
    fn from(value: InitData) -> Self {
        Self::InitData(Box::new(value))
    }
}

impl From<HeartBeat> for Message {
    fn from(value: HeartBeat) -> Self {
        Self::HeartBeat(Box::new(value))
    }
}

impl From<HeartBeatReply> for Message {
    fn from(value: HeartBeatReply) -> Self {
        Self::HeartBeatReply(Box::new(value))
    }
}

impl Serialize for Message {
    fn serialize(&self) -> Result<Vec<std::primitive::u8>> {
        match &self {
            Message::SyncMessage(value) => value.serialize(),
            Message::RpcCall(value) => value.serialize(),
            Message::InitRequest(value) => value.serialize(),
            Message::InitData(value) => value.serialize(),
            Message::HeartBeat(value) => value.serialize(),
            Message::HeartBeatReply(value) => value.serialize(),
        }
    }
}

impl Deserialize for Message {
    fn parse(b: &[std::primitive::u8]) -> Result<(std::primitive::usize, Self)> {
        // TODO this is a dirty hack, we should parse the VariantList at this point and get the type out
        // of it properly instead of just raw parsing into it
        let (_, message_type) = i32::parse(&b[9..13])?;

        match MessageType::from(message_type) {
            MessageType::SyncMessage => {
                let (size, res) = SyncMessage::parse(b)?;

                Ok((size, Message::SyncMessage(Box::new(res))))
            }
            MessageType::RpcCall => {
                let (size, res) = RpcCall::parse(b)?;

                Ok((size, Message::RpcCall(Box::new(res))))
            }
            MessageType::InitRequest => {
                let (size, res) = InitRequest::parse(b)?;

                Ok((size, Message::InitRequest(Box::new(res))))
            }
            MessageType::InitData => {
                let (size, res) = InitData::parse(b)?;

                Ok((size, Message::InitData(Box::new(res))))
            }
            MessageType::HeartBeat => {
                let (size, res) = HeartBeat::parse(b)?;

                Ok((size, Message::HeartBeat(Box::new(res))))
            }
            MessageType::HeartBeatReply => {
                let (size, res) = HeartBeatReply::parse(b)?;

                Ok((size, Message::HeartBeatReply(Box::new(res))))
            }
        }
    }
}

/// Type of an SignalProxy Message
/// The first element in the VariantList that is received
#[repr(i32)]
#[derive(Debug, Copy, Clone, PartialEq, FromPrimitive, ToPrimitive)]
pub enum MessageType {
    /// Bidirectional
    SyncMessage = 0x00000001,
    /// Bidirectional
    RpcCall = 0x00000002,
    InitRequest = 0x00000003,
    InitData = 0x00000004,
    /// Bidirectional
    HeartBeat = 0x00000005,
    /// Bidirectional
    HeartBeatReply = 0x00000006,
}

impl From<i32> for MessageType {
    fn from(val: i32) -> Self {
        match val {
            0x00000001 => MessageType::SyncMessage,
            0x00000002 => MessageType::RpcCall,
            0x00000003 => MessageType::InitRequest,
            0x00000004 => MessageType::InitData,
            0x00000005 => MessageType::HeartBeat,
            0x00000006 => MessageType::HeartBeatReply,
            _ => unimplemented!(),
        }
    }
}
