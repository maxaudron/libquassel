use libquassel_derive::{NetworkList, NetworkMap};

use crate::Result;
use crate::message::{Class, Syncable};
use crate::primitive::IdentityId;
#[allow(unused_imports)]
use crate::primitive::Variant;

/// Store an Identities SSL Certificate and Key
#[derive(Debug, Clone, PartialEq, NetworkList, NetworkMap, Default)]
pub struct CertManager {
    #[network(rename = "sslKey", variant = "ByteArray")]
    pub ssl_key: String,
    #[network(rename = "sslCert", variant = "ByteArray")]
    pub ssl_cert: String,

    /// ID of the Identity this object belongs to
    ///
    /// Not present in the network presentation and must be initialized by the user or
    /// [crate::session::SessionManager]
    #[network(skip, default)]
    pub identity_id: IdentityId,
}

impl CertManager {
    pub fn set_ssl_cert(&mut self, cert: String) -> Result<()> {
        #[cfg(feature = "server")]
        self.send_sync("setSslCert", vec![Variant::ByteArray(cert.clone())])?;

        self.ssl_cert = cert;

        Ok(())
    }

    pub fn set_ssl_key(&mut self, key: String) -> Result<()> {
        #[cfg(feature = "server")]
        self.send_sync("setSslKey", vec![Variant::ByteArray(key.clone())])?;

        self.ssl_key = key;

        Ok(())
    }
}

#[cfg(feature = "client")]
impl crate::message::StatefulSyncableClient for CertManager {
    fn sync_custom(&mut self, mut msg: crate::message::SyncMessage) -> Result<()>
    where
        Self: Sized,
    {
        match msg.slot_name.as_str() {
            "setSslCert" => self.set_ssl_cert(get_param!(msg)),
            "setSslKey" => self.set_ssl_key(get_param!(msg)),
            unknown => Err(crate::ProtocolError::UnknownMsgSlotName(unknown.to_string())),
        }
    }
}

#[cfg(feature = "server")]
impl crate::message::StatefulSyncableServer for CertManager {}

impl Syncable for CertManager {
    const CLASS: Class = Class::CertManager;

    fn object_name(&self) -> Option<impl ToString> {
        Some(self.identity_id.0)
    }
}
