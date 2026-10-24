use crate::error::ProtocolError;
use crate::primitive::{Variant, VariantMap};
use crate::HandshakeSerialize;

/// ClientLoginReject is received after the client failed to login
/// It contains an error message as String
#[derive(Debug, Clone)]
pub struct ClientLoginReject {
    pub error: String,
}

impl HandshakeSerialize for ClientLoginReject {
    fn serialize(&self) -> Result<Vec<u8>, ProtocolError> {
        let mut values: VariantMap = VariantMap::with_capacity(1);
        values.insert(
            "MsgType".to_string(),
            Variant::String("ClientLoginReject".to_string()),
        );
        values.insert("Error".to_string(), Variant::String(self.error.clone()));
        HandshakeSerialize::serialize(&values)
    }
}

impl TryFrom<VariantMap> for ClientLoginReject {
    type Error = ProtocolError;

    #[tracing::instrument(level = "trace")]
    fn try_from(mut input: VariantMap) -> Result<Self, Self::Error> {
        Ok(ClientLoginReject {
            error: input
                .remove("Error")
                .ok_or_else(|| ProtocolError::MissingField("Error".to_string()))?
                .try_into()?,
        })
    }
}
