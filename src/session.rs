//! Generic Session handling implementation
//!
//! This module provides a relativly generic example implementation for handling the whole quassel session in
//! an application. This won't be usable in all cases but e.g. imediate mode GUIs can use it directly.

use std::{
    collections::{HashMap, HashSet},
    ops::DerefMut,
};

#[cfg(feature = "client")]
use crate::message::StatefulSyncableClient;
#[cfg(feature = "server")]
use crate::message::StatefulSyncableServer;

use tracing::{debug, error, warn};

use crate::{
    MsgProxyError,
    error::ProtocolError,
    message::{
        Class, InitData, InitRequest, MSG_PROXY, SyncMessage, Syncable, handshake::SessionInit, objects::{Types, *}
    },
    primitive::{BufferId, BufferInfo, IdentityId, NetworkId},
};

/// Central struct that hold all our state
#[derive(Default, Debug)]
pub struct Session {
    pub alias_manager: AliasManager,
    pub buffer_syncer: BufferSyncer,
    pub backlog_manager: BacklogManager,
    pub buffer_view_manager: BufferViewManager,
    pub cert_manager: HashMap<IdentityId, CertManager>,
    pub core_info: CoreInfo,
    pub highlight_rule_manager: HighlightRuleManager,
    pub identities: HashMap<IdentityId, Identity>,
    pub ignore_list_manager: IgnoreListManager,
    pub networks: HashMap<NetworkId, Network>,
    pub network_config: NetworkConfig,

    pub buffers: HashMap<BufferId, BufferInfo>,
}

/// The Session Trait is the main point of entry and implements the basic logic
///
/// Default implementations to handle sync and init of data structures is provided and you only have to
/// provide the getter functions.
pub trait SessionManager {
    fn alias_manager(&mut self) -> impl DerefMut<Target = AliasManager>;
    fn buffer_syncer(&mut self) -> impl DerefMut<Target = BufferSyncer>;
    fn backlog_manager(&mut self) -> impl DerefMut<Target = BacklogManager>;
    fn buffer_view_manager(&mut self) -> impl DerefMut<Target = BufferViewManager>;
    fn cert_manager(&mut self) -> impl DerefMut<Target = HashMap<IdentityId, CertManager>>;
    fn core_info(&mut self) -> impl DerefMut<Target = CoreInfo>;
    fn highlight_rule_manager(&mut self) -> impl DerefMut<Target = HighlightRuleManager>;
    fn identities(&mut self) -> impl DerefMut<Target = HashMap<IdentityId, Identity>>;
    fn ignore_list_manager(&mut self) -> impl DerefMut<Target = IgnoreListManager>;
    fn networks(&mut self) -> impl DerefMut<Target = HashMap<NetworkId, Network>>;
    fn network_config(&mut self) -> impl DerefMut<Target = NetworkConfig>;

    fn buffers(&mut self) -> impl DerefMut<Target = HashMap<BufferId, BufferInfo>>;

    /// Handles an incoming [SyncMessage] and passes it on to the correct destination Object.
    fn sync(&mut self, msg: SyncMessage) -> Result<(), ProtocolError>
    where
        Self: Sized,
    {
        match msg.class_name {
            Class::AliasManager => self.alias_manager().sync(msg),
            Class::BacklogManager => self.backlog_manager().sync(msg),
            Class::BufferSyncer => self.buffer_syncer().sync(msg),
            Class::BufferViewConfig => Ok(()),
            Class::BufferViewManager => self.buffer_view_manager().sync(msg),
            Class::CoreInfo => self.core_info().sync(msg),
            // Synced via CoreInfo
            Class::CoreData => Ok(()),
            Class::HighlightRuleManager => self.highlight_rule_manager().sync(msg),
            Class::Identity => {
                let identity_id: i32 = msg.object_name.parse()?;
                if let Some(identity) = self.identities().get_mut(&identity_id.into()) {
                    identity.sync(msg)?;
                } else {
                    warn!("could not find identity with id: {:?}", identity_id);
                }
                Ok(())
            }
            Class::IgnoreListManager => self.ignore_list_manager().sync(msg),
            Class::CertManager => {
                let identity_id: i32 = msg.object_name.parse()?;
                if let Some(cert_manager) = self.cert_manager().get_mut(&identity_id.into()) {
                    cert_manager.sync(msg)?;
                } else {
                    warn!("could not find CertManager for identity: {:?}", identity_id);
                };

                Ok(())
            }
            Class::Network => {
                let id: i32 = msg.object_name.parse()?;
                if let Some(network) = self.networks().get_mut(&id.into()) {
                    network.sync(msg)?;
                }
                Ok(())
            }
            // NetworkInfo does not receive SyncMessages directly but via Network
            Class::NetworkInfo => Ok(()),
            Class::NetworkConfig => match msg.object_name.as_ref() {
                "GlobalNetworkConfig" => self.network_config().sync(msg),
                _ => {
                    error!(
                        "received network config sync with unknown object name: {}",
                        msg.object_name
                    );
                    Ok(())
                }
            },
            Class::IrcChannel => {
                let mut object_name = msg.object_name.split('/');
                let network_id: i32 = object_name
                    .next()
                    .ok_or_else(|| ProtocolError::MissingField("NetworkId".to_string()))?
                    .parse()?;
                let channel = object_name
                    .next()
                    .ok_or_else(|| ProtocolError::MissingField("Channel".to_string()))?;

                debug!("Syncing IrcChannel {} in Network {:?}", channel, network_id);

                if let Some(network) = self.networks().get_mut(&network_id.into()) {
                    if network.irc_channels.get_mut(channel).is_none() {
                        warn!(
                            "Could not find IrcChannel {} in Network {:?}",
                            channel, network_id
                        )
                    } else {
                        match msg.slot_name.as_str() {
                            "addChannelMode" => {
                                let mut msg = msg.clone();
                                let mode: char = get_param!(msg);
                                let mode_type: ChannelModeType = network.get_channel_mode_type(mode);

                                network
                                    .irc_channels
                                    .get_mut(channel)
                                    .ok_or_else(|| ProtocolError::MissingField(channel.to_string()))?
                                    .add_channel_mode(mode_type, mode, get_param!(msg));
                                Ok(())
                            }
                            "removeChannelMode" => {
                                let mut msg = msg.clone();
                                let mode: char = get_param!(msg);
                                let mode_type: ChannelModeType = network.get_channel_mode_type(mode);

                                network
                                    .irc_channels
                                    .get_mut(channel)
                                    .ok_or_else(|| ProtocolError::MissingField(channel.to_string()))?
                                    .remove_channel_mode(mode_type, mode, get_param!(msg));
                                Ok(())
                            }
                            _ => network
                                .irc_channels
                                .get_mut(channel)
                                .ok_or_else(|| ProtocolError::MissingField(channel.to_string()))?
                                .sync(msg.clone()),
                        }?;
                    }
                }
                Ok(())
            }
            Class::IrcUser => {
                let mut object_name = msg.object_name.split('/');
                let network_id: i32 = object_name
                    .next()
                    .ok_or_else(|| ProtocolError::MissingField("NetworkId".to_string()))?
                    .parse()?;
                let user = object_name
                    .next()
                    .ok_or_else(|| ProtocolError::MissingField("User".to_string()))?;

                debug!("Syncing IrcUser {} in Network {:?}", user, network_id);

                if let Some(network) = self.networks().get_mut(&network_id.into()) {
                    if let Some(user) = network.irc_users.get_mut(user) {
                        user.sync(msg)?;
                        // TODO we probably need to deal with the quit here?
                        // and remove the user from the network
                    } else {
                        warn!("Could not find IrcUser {} in Network {:?}", user, network_id)
                    }
                }
                Ok(())
            }
            Class::Unknown => {
                warn!("received unknown object syncmessage: {:?}", msg);
                Ok(())
            }
        }
    }

    /// Transfer data from [SessionInit] received after the handshake into our session stores and
    /// send off initial [InitRequest] for networks and the [BufferViewManager]
    fn session_init(&mut self, data: SessionInit) -> Result<(), ProtocolError> {
        let proxy = MSG_PROXY.get().ok_or(MsgProxyError::NotInitialized)?;

        let buffers = data.buffers;
        self.backlog_manager().init_buffers(&buffers)?;

        let mut servers = HashSet::new();
        buffers.iter().for_each(|b| {
            servers.insert(b.network_id);
        });

        for id in servers {
            proxy.send(
                InitRequest {
                    class_name: Network::CLASS,
                    object_name: id.to_string(),
                }
                .into(),
            )?;
        }

        proxy.send(
            InitRequest {
                class_name: BufferViewManager::CLASS,
                object_name: String::default(),
            }
            .into(),
        )?;

        for identity in data.identities {
            self.identities().insert(identity.identity_id, identity);
        }

        self.buffers().extend(buffers.iter().cloned().map(|b| (b.id, b)));

        Ok(())
    }

    /// Handles an [InitData] messages and initializes the SessionManagers Objects.
    /// TODO handle automatic sending of InitRequest for whatever objects will need that.
    fn init(&mut self, data: InitData) -> Result<(), ProtocolError> {
        match data.init_data {
            Types::AliasManager(data) => self.alias_manager().init(*data),
            Types::BufferSyncer(data) => self.buffer_syncer().init(*data),
            Types::BufferViewConfig(data) => self.buffer_view_manager().init_buffer_view_config(*data),
            Types::BufferViewManager(data) => {
                for id in data.buffer_view_configs.keys() {
                    MSG_PROXY.get().ok_or(MsgProxyError::NotInitialized)?.send(
                        InitRequest {
                            class_name: BufferViewConfig::CLASS,
                            object_name: id.to_string(),
                        }
                        .into(),
                    )?;
                }
                self.buffer_view_manager().init(*data)
            }
            Types::CoreInfo(data) => self.core_info().init(*data),
            Types::CoreData(data) => self.core_info().set_core_data(*data)?,
            Types::HighlightRuleManager(data) => self.highlight_rule_manager().init(*data),
            Types::IgnoreListManager(data) => self.ignore_list_manager().init(*data),
            Types::CertManager(mut cert_manager) => {
                let id: IdentityId = IdentityId(data.object_name.parse()?);
                cert_manager.identity_id = id;
                self.cert_manager().insert(id, *cert_manager);
            }
            Types::Network(mut network) => {
                let id: NetworkId = NetworkId(data.object_name.parse()?);
                network.id = id;
                network.network_info.network_id = id;
                self.networks().insert(id, *network);
            }
            Types::Identity(identity) => {
                let id: IdentityId = IdentityId(data.object_name.parse()?);
                self.identities().insert(id, *identity);
            }
            Types::IrcChannel(mut channel) => {
                let mut name = data.object_name.split("/");
                let network_id = name
                    .next()
                    .ok_or(ProtocolError::BrokenObjectName(data.object_name.clone()))?
                    .parse::<i32>()?
                    .into();
                let name = name
                    .next()
                    .ok_or(ProtocolError::BrokenObjectName(data.object_name.clone()))?;
                channel.network_id = network_id;
                if let Some(network) = self.networks().get_mut(&network_id) {
                    network.add_channel(name, *channel)
                } else {
                    warn!("got irc channel: {name} but its network ({network_id:?}) is not initialized yet")
                }
                // TODO this could potentially lead to problems if we get out of order messages
                // and we get the channels before we could init the network
                // same thing below
            }
            Types::IrcUser(mut user) => {
                let mut name = data.object_name.split("/");
                let network_id = name
                    .next()
                    .ok_or(ProtocolError::BrokenObjectName(data.object_name.clone()))?
                    .parse::<i32>()?
                    .into();
                let name = name
                    .next()
                    .ok_or(ProtocolError::BrokenObjectName(data.object_name.clone()))?;
                user.network_id = network_id;
                if let Some(network) = self.networks().get_mut(&network_id) {
                    network.add_user(name, *user)
                }
            }
            Types::NetworkInfo(_) => (),
            Types::NetworkConfig(_) => (),
            Types::Unknown(_) => (),
        };

        Ok(())
    }
}

impl SessionManager for Session {
    fn alias_manager(&mut self) -> impl DerefMut<Target = AliasManager> {
        &mut self.alias_manager
    }

    fn buffer_syncer(&mut self) -> impl DerefMut<Target = BufferSyncer> {
        &mut self.buffer_syncer
    }

    fn backlog_manager(&mut self) -> impl DerefMut<Target = BacklogManager> {
        &mut self.backlog_manager
    }

    fn buffer_view_manager(&mut self) -> impl DerefMut<Target = BufferViewManager> {
        &mut self.buffer_view_manager
    }

    fn cert_manager(&mut self) -> impl DerefMut<Target = HashMap<IdentityId, CertManager>> {
        &mut self.cert_manager
    }

    fn core_info(&mut self) -> impl DerefMut<Target = CoreInfo> {
        &mut self.core_info
    }

    fn highlight_rule_manager(&mut self) -> impl DerefMut<Target = HighlightRuleManager> {
        &mut self.highlight_rule_manager
    }

    fn identities(&mut self) -> impl DerefMut<Target = HashMap<IdentityId, Identity>> {
        &mut self.identities
    }

    fn ignore_list_manager(&mut self) -> impl DerefMut<Target = IgnoreListManager> {
        &mut self.ignore_list_manager
    }

    fn networks(&mut self) -> impl DerefMut<Target = HashMap<NetworkId, Network>> {
        &mut self.networks
    }

    fn network_config(&mut self) -> impl DerefMut<Target = NetworkConfig> {
        &mut self.network_config
    }

    fn buffers(&mut self) -> impl DerefMut<Target = HashMap<BufferId, BufferInfo>> {
        &mut self.buffers
    }
}
