#![allow(unused_variables, unused_imports)]
#![allow(non_snake_case, dead_code)]

use std::collections::{BTreeMap, HashMap};

use libquassel_derive::{NetworkMap, sync};

use crate::message::{Class, NetworkMap, Syncable};
#[cfg(feature = "client")]
use crate::primitive::BufferInfo;
use crate::primitive::{BufferId, Message, MessageType, MsgId, VariantList, VariantMap};
use crate::{ProtocolError, Result};

/// Receive and Request Backlog
/// All "request" functions are Client to Server and all "receive" functions are Server to Client
#[derive(Clone, Debug, std::cmp::PartialEq, Default)]
pub struct BacklogManager {
    pub messages: HashMap<BufferId, BTreeMap<MsgId, Message>>,
}

impl NetworkMap for BacklogManager {
    type Item = VariantMap;

    fn to_network_map(&self) -> Result<Self::Item> {
        Ok(VariantMap::new())
    }

    fn from_network_map(input: &mut Self::Item) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        Ok(Self {
            messages: HashMap::new(),
        })
    }
}

#[cfg(feature = "client")]
#[cfg_attr(docsrs, doc(cfg(feature = "client")))]
impl BacklogManager {
    pub fn init_buffers(&mut self, buffers: &Vec<BufferInfo>) -> Result<()> {
        for buf in buffers {
            self.messages.insert(buf.id, BTreeMap::new());
        }

        Ok(())
    }

    /// Insert the messages into the buffer specified by `buffer_id`
    pub fn insert_backlog_in_buffer(&mut self, buffer_id: BufferId, messages: VariantList) -> Result<()> {
        let buffer = self
            .messages
            .get_mut(&buffer_id)
            .ok_or(ProtocolError::BufferNotFound(buffer_id))?;
        let messages: Vec<Message> = messages.into_iter().filter_map(|m| m.try_into().ok()).collect();

        for msg in messages {
            buffer.insert(msg.msg_id, msg);
        }

        Ok(())
    }

    pub fn insert_backlog(&mut self, messages: VariantList) -> Result<()> {
        let messages: Vec<Message> = messages.into_iter().filter_map(|m| m.try_into().ok()).collect();

        for msg in messages {
            let buffer = self
                .messages
                .get_mut(&msg.buffer.id)
                .ok_or(ProtocolError::BufferNotFound(msg.buffer.id))?;
            buffer.insert(msg.msg_id, msg);
        }

        Ok(())
    }
}

impl BacklogManager {
    /// Loads backlog for `bufferId`, starting at message `first`, up to `last`
    /// (plus `additional` more messages after `last`) but at most `limit`
    /// messages total.
    ///
    /// Setting -1 for first or last unbounds the limits so to say fetch the last 500 messages on
    /// client connect you run `requestBacklog(0, -1, -1, 500, 0)`
    pub fn request_backlog(
        &self,
        buffer_id: BufferId,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
    ) -> Result<()> {
        #[cfg(feature = "client")]
        sync!("requestBacklog", [buffer_id, first, last, limit, additional])?;

        Ok(())
    }

    /// Same as `requestBacklog`, but only messages of a certain message `type`
    /// with certain `flags` set.
    pub fn request_backlog_filtered(
        &self,
        buffer_id: BufferId,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        msgtype: MessageType,
        flags: i32,
    ) -> Result<()> {
        #[cfg(feature = "client")]
        sync!(
            "requestBacklogFiltered",
            [buffer_id, first, last, limit, additional, msgtype.bits(), flags]
        )?;

        Ok(())
    }

    /// Same as `requestBacklog`, but applied to all buffers.
    pub fn request_backlog_all(&self, first: MsgId, last: MsgId, limit: i32, additional: i32) -> Result<()> {
        #[cfg(feature = "client")]
        sync!("requestBacklogAll", [first, last, limit, additional])?;

        Ok(())
    }

    /// Same as `requestBacklogFiltered`, but applied to all buffers.
    pub fn request_backlog_all_filtered(
        &self,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        msgtype: MessageType,
        flags: i32,
    ) -> Result<()> {
        #[cfg(feature = "client")]
        sync!(
            "requestBacklogAllFiltered",
            [first, last, limit, additional, msgtype.bits(), flags]
        )?;

        Ok(())
    }

    /// The response to `requestBacklog`, with the messages encoded as Variants
    /// in the `messages` parameter.
    pub fn receive_backlog(
        &mut self,
        buffer_id: BufferId,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        messages: VariantList,
    ) -> Result<()> {
        #[cfg(feature = "server")]
        sync!(
            "receiveBacklog",
            [buffer_id, first, last, limit, additional, messages]
        )?;

        #[cfg(feature = "client")]
        self.insert_backlog_in_buffer(buffer_id, messages)?;

        Ok(())
    }

    /// The response to `requestBacklogFiltered`, with the messages encoded as
    /// Variants in the `messages` parameter.
    pub fn receive_backlog_filtered(
        &mut self,
        buffer_id: BufferId,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        msgtype: MessageType,
        flags: i32,
        messages: VariantList,
    ) -> Result<()> {
        #[cfg(feature = "server")]
        sync!(
            "receiveBacklogFiltered",
            [
                buffer_id,
                first,
                last,
                limit,
                additional,
                msgtype.bits(),
                flags,
                messages
            ]
        )?;

        #[cfg(feature = "client")]
        self.insert_backlog_in_buffer(buffer_id, messages)?;

        Ok(())
    }

    /// Same as `receiveBacklog`, but applied to all buffers.
    pub fn receive_backlog_all(
        &mut self,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        messages: VariantList,
    ) -> Result<()> {
        #[cfg(feature = "server")]
        sync!("receiveBacklogAll", [first, last, limit, additional, messages])?;

        #[cfg(feature = "client")]
        self.insert_backlog(messages)?;

        Ok(())
    }

    /// Same as `receiveBacklogFiltered`, but applied to all buffers.
    pub fn receive_backlog_all_filtered(
        &mut self,
        first: MsgId,
        last: MsgId,
        limit: i32,
        additional: i32,
        msgtype: MessageType,
        flags: i32,
        messages: VariantList,
    ) -> Result<()> {
        #[cfg(feature = "server")]
        sync!(
            "receiveBacklogAllFiltered",
            [first, last, limit, additional, msgtype.bits(), flags, messages]
        )?;

        #[cfg(feature = "client")]
        self.insert_backlog(messages)?;

        Ok(())
    }
}

#[cfg(feature = "client")]
impl crate::message::StatefulSyncableClient for BacklogManager {
    fn sync(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        match msg.slot_name.as_str() {
            "update" => {
                crate::message::StatefulSyncableClient::update(
                    self,
                    msg.params
                        .pop()
                        .ok_or(crate::ProtocolError::WrongVariant)?
                        .try_into()?,
                )?;
                Ok(())
            }
            _ => crate::message::StatefulSyncableClient::sync_custom(self, msg),
        }
    }

    fn sync_custom(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        #[allow(clippy::match_single_binding)]
        match msg.slot_name.as_str() {
            "receiveBacklog" => self.receive_backlog(
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
            ),
            "receiveBacklogFiltered" => self.receive_backlog_filtered(
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                MessageType::from_bits(get_param!(msg)).ok_or(ProtocolError::UnknownMsgType)?,
                get_param!(msg),
                get_param!(msg),
            ),
            "receiveBacklogAll" => self.receive_backlog_all(
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
            ),
            "receiveBacklogAllFiltered" => self.receive_backlog_all_filtered(
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                get_param!(msg),
                MessageType::from_bits(get_param!(msg)).ok_or(ProtocolError::UnknownMsgType)?,
                get_param!(msg),
                get_param!(msg),
            ),
            _ => Ok(()),
        }
    }
}

#[cfg(feature = "server")]
impl crate::message::StatefulSyncableServer for BacklogManager {}

impl Syncable for BacklogManager {
    const CLASS: Class = Class::BacklogManager;
}
