use crate::{
    Result,
    message::{Class, NetworkMap, Syncable},
    primitive::{DateTime, NetworkId, StringList, USERTYPE, VariantMap},
    serialize::{Deserialize, Serialize, VariantType},
};

use itertools::Itertools;
#[cfg(feature = "server")]
use libquassel_derive::sync;
use libquassel_derive::{NetworkList, NetworkMap, Setters};

/// IRC User on a network including the channels they are in
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, NetworkList, NetworkMap, Setters)]
#[network(repr = "maplist")]
pub struct IrcUser {
    pub user: String,
    pub host: String,
    pub nick: String,
    #[network(rename = "realName")]
    pub real_name: String,
    pub account: String,
    pub away: bool,
    #[network(rename = "awayMessage")]
    pub away_message: String,
    #[network(rename = "idleTime")]
    pub idle_time: DateTime,
    #[network(rename = "loginTime")]
    pub login_time: DateTime,
    pub server: String,
    #[network(rename = "ircOperator")]
    pub irc_operator: String,
    // TODO last away message
    // #[quassel(name = "lastAwayMessage")]
    // pub last_away_message: i32,
    #[network(rename = "lastAwayMessageTime")]
    pub last_away_message_time: DateTime,
    #[network(rename = "whoisServiceReply")]
    pub whois_service_reply: String,
    #[network(rename = "suserHost")]
    pub suser_host: String,
    pub encrypted: bool,
    pub channels: StringList,
    #[network(rename = "userModes")]
    pub user_modes: String,

    /// ID of the network this object belongs to
    ///
    /// Not present in the network presentation and must be initialized by the user or
    /// [crate::session::SessionManager]
    #[network(rename = "test", skip, default)]
    pub network_id: NetworkId,
}

impl VariantType for IrcUser {
    const TYPE: u32 = USERTYPE;
    const NAME: &str = "IrcUser";
}

impl Serialize for IrcUser {
    fn serialize(&self) -> Result<Vec<u8>> {
        self.to_network_map()?.serialize()
    }
}

impl Deserialize for IrcUser {
    fn parse(b: &[u8]) -> Result<(usize, Self)>
    where
        Self: std::marker::Sized,
    {
        let (vlen, mut value) = VariantMap::parse(b)?;
        Ok((vlen, Self::from_network_map(&mut value)?))
    }
}

impl IrcUser {
    pub fn add_user_modes(&mut self, modes: String) -> Result<()> {
        for mode in modes.chars() {
            if !self.user_modes.contains(mode) {
                self.user_modes.push(mode);
            }
        }

        #[cfg(feature = "server")]
        return sync!("addUserModes", [modes]);

        #[cfg(feature = "client")]
        return Ok(());
    }

    pub fn remove_user_modes(&mut self, modes: String) -> Result<()> {
        for mode in modes.chars() {
            if self.user_modes.contains(mode) {
                self.user_modes = self.user_modes.chars().filter(|c| *c != mode).collect();
            }
        }

        #[cfg(feature = "server")]
        return sync!("removeUserModes", [modes]);

        #[cfg(feature = "client")]
        return Ok(());
    }

    pub fn update_hostmask(&mut self, _mask: String) -> Result<()> {
        Ok(())
    }

    pub fn join_channel(&mut self, channel: String) -> Result<()> {
        if !self.channels.contains(&channel) {
            self.channels.push(channel.clone())
        }

        #[cfg(feature = "server")]
        return sync!("partChannel", [channel]);

        #[cfg(feature = "client")]
        return Ok(());
    }

    pub fn part_channel(&mut self, channel: String) -> Result<()> {
        if let Some((i, _)) = self.channels.iter().find_position(|c| **c == channel) {
            self.channels.remove(i);
        }

        #[cfg(feature = "server")]
        return sync!("partChannel", [channel]);

        #[cfg(feature = "client")]
        return Ok(());
    }

    pub fn quit(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(feature = "client")]
impl crate::message::StatefulSyncableClient for IrcUser {
    fn sync_custom(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        match msg.slot_name.as_str() {
            "addUserModes" => self.add_user_modes(get_param!(msg)),
            "joinChannel" => self.join_channel(get_param!(msg)),
            "partChannel" => self.part_channel(get_param!(msg)),
            "quit" => self.quit(),
            "removeUserModes" => self.remove_user_modes(get_param!(msg)),
            "setAccount" => self.set_account(get_param!(msg)),
            "setAway" => self.set_away(get_param!(msg)),
            "setAwayMessage" => self.set_away_message(get_param!(msg)),
            "setEncrypted" => self.set_encrypted(get_param!(msg)),
            "setHost" => self.set_host(get_param!(msg)),
            "setIdleTime" => self.set_idle_time(get_param!(msg)),
            "setIrcOperator" => self.set_irc_operator(get_param!(msg)),
            // TODO
            // "setLastAwayMessage" => self.,
            "setLastAwayMessageTime" => self.set_last_away_message_time(get_param!(msg)),
            "setLoginTime" => self.set_login_time(get_param!(msg)),
            "setNick" => self.set_nick(get_param!(msg)),
            "setRealName" => self.set_real_name(get_param!(msg)),
            "setServer" => self.set_server(get_param!(msg)),
            "setSuserHost" => self.set_suser_host(get_param!(msg)),
            "setUser" => self.set_user(get_param!(msg)),
            "setUserModes" => self.set_user_modes(get_param!(msg)),
            "setWhoisServiceReply" => self.set_whois_service_reply(get_param!(msg)),
            "updateHostmask" => self.update_hostmask(get_param!(msg)),
            unknown => Err(crate::ProtocolError::UnknownMsgSlotName(unknown.to_string())),
        }
    }
}

#[cfg(feature = "server")]
impl crate::message::StatefulSyncableServer for IrcUser {}

impl Syncable for IrcUser {
    const CLASS: Class = Class::IrcUser;

    fn object_name(&self) -> Option<impl ToString> {
        Some(format!("{}/{}", self.network_id.0, self.user))
    }
}

#[cfg(test)]
mod tests {
    use crate::message::signalproxy::NetworkMap;
    use crate::primitive::{DateTimeTools, Variant, VariantMap};

    use super::*;

    fn get_runtime() -> IrcUser {
        IrcUser {
            network_id: NetworkId::default(),
            user: s!("NickServ"),
            host: s!("services"),
            nick: s!("NickServ"),
            real_name: s!(""),
            account: s!(""),
            away: false,
            away_message: s!(""),
            idle_time: DateTime::epoch(),
            login_time: DateTime::epoch(),
            server: s!(""),
            irc_operator: s!(""),
            // last_away_message: 0,
            last_away_message_time: DateTime::epoch(),
            whois_service_reply: s!(""),
            suser_host: s!(""),
            encrypted: false,
            channels: StringList::new(),
            user_modes: s!(""),
        }
    }

    fn get_network() -> VariantMap {
        map! {
            s!("suserHost") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("lastAwayMessageTime") => Variant::VariantList(vec!
                [
                    Variant::DateTime(
                        DateTime::epoch(),
                    ),
                ],
            ),
            s!("away") => Variant::VariantList(vec!
                [
                    Variant::bool(
                        false,
                    ),
                ],
            ),
            s!("ircOperator") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("account") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("loginTime") => Variant::VariantList(vec!
                [
                    Variant::DateTime(
                        DateTime::epoch()
                    ),
                ],
            ),
            s!("userModes") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("host") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!("services"),
                    ),
                ],
            ),
            s!("whoisServiceReply") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("channels") => Variant::VariantList(vec!
                [
                    Variant::StringList(vec!
                        [],
                    ),
                ],
            ),
            s!("realName") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("nick") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!("NickServ"),
                    ),
                ],
            ),
            s!("idleTime") => Variant::VariantList(vec!
                [
                    Variant::DateTime(
                        DateTime::epoch()
                    ),
                ],
            ),
            s!("encrypted") => Variant::VariantList(vec!
                [
                    Variant::bool(
                        false,
                    ),
                ],
            ),
            s!("awayMessage") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
            s!("user") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!("NickServ"),
                    ),
                ],
            ),
            s!("server") => Variant::VariantList(vec!
                [
                    Variant::String(
                        s!(""),
                    ),
                ],
            ),
        }
    }

    #[test]
    fn ircuser_to_network() {
        assert_eq!(get_runtime().to_network_map().unwrap(), get_network())
    }

    #[test]
    fn ircuser_from_network() {
        assert_eq!(
            IrcUser::from_network_map(&mut get_network()).unwrap(),
            get_runtime()
        )
    }

    #[test]
    fn vec_ircuser_to_network() {
        assert_eq!(get_runtime().to_network_map().unwrap(), get_network())
    }
}
