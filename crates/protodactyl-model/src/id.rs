use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use crate::error::{ErrorCode, ProtodactylError, Result};

pub const ID_HINT: &str =
    "IDs are lowercase letters and digits separated by single hyphens, e.g. \"sign-in-button\"";

pub(crate) fn is_kebab(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct NodeId(String);

impl NodeId {
    pub fn new(s: &str) -> Result<NodeId> {
        if is_kebab(s) {
            Ok(NodeId(s.to_string()))
        } else {
            Err(
                ProtodactylError::new(ErrorCode::InvalidId, format!("invalid id {s:?}"))
                    .with_hint(ID_HINT),
            )
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for NodeId {
    type Err = ProtodactylError;

    fn from_str(s: &str) -> Result<Self> {
        NodeId::new(s)
    }
}

impl TryFrom<String> for NodeId {
    type Error = ProtodactylError;

    fn try_from(s: String) -> Result<Self> {
        NodeId::new(&s)
    }
}

impl From<NodeId> for String {
    fn from(id: NodeId) -> String {
        id.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScreenRef {
    pub screen: NodeId,
    pub state: Option<NodeId>,
}

impl ScreenRef {
    pub fn parse(s: &str) -> Result<ScreenRef> {
        match s.split_once('@') {
            Some((screen, state)) => Ok(ScreenRef {
                screen: NodeId::new(screen)?,
                state: Some(NodeId::new(state)?),
            }),
            None => Ok(ScreenRef {
                screen: NodeId::new(s)?,
                state: None,
            }),
        }
    }
}

impl fmt::Display for ScreenRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.state {
            Some(state) => write!(f, "{}@{}", self.screen, state),
            None => write!(f, "{}", self.screen),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct NodeAddress {
    pub screen: NodeId,
    pub path: Vec<NodeId>,
}

impl NodeAddress {
    pub fn parse(s: &str) -> Result<NodeAddress> {
        let (screen, rest) = s.split_once('/').ok_or_else(|| {
            ProtodactylError::new(ErrorCode::InvalidId, format!("invalid node address {s:?}"))
                .with_hint(
                "node addresses look like \"screen/node\", e.g. \"home/card-burger\"; for flow link, FROM is screen/node and --on is a trigger",
            )
        })?;
        let path = rest
            .split('.')
            .map(NodeId::new)
            .collect::<Result<Vec<_>>>()?;
        Ok(NodeAddress {
            screen: NodeId::new(screen)?,
            path,
        })
    }
}

impl fmt::Display for NodeAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/", self.screen)?;
        for (i, part) in self.path.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            write!(f, "{part}")?;
        }
        Ok(())
    }
}

impl FromStr for NodeAddress {
    type Err = ProtodactylError;

    fn from_str(s: &str) -> Result<Self> {
        NodeAddress::parse(s)
    }
}

impl TryFrom<String> for NodeAddress {
    type Error = ProtodactylError;

    fn try_from(s: String) -> Result<Self> {
        NodeAddress::parse(&s)
    }
}

impl From<NodeAddress> for String {
    fn from(a: NodeAddress) -> String {
        a.to_string()
    }
}

const ID_PATTERN: &str = "^[a-z0-9]+(-[a-z0-9]+)*$";
const ADDRESS_PATTERN: &str =
    r"^[a-z0-9]+(-[a-z0-9]+)*/[a-z0-9]+(-[a-z0-9]+)*(\.[a-z0-9]+(-[a-z0-9]+)*)*$";

impl JsonSchema for NodeId {
    fn schema_name() -> Cow<'static, str> {
        "NodeId".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": ID_PATTERN,
            "description": "Kebab-case identifier"
        })
    }
}

impl JsonSchema for NodeAddress {
    fn schema_name() -> Cow<'static, str> {
        "NodeAddress".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": ADDRESS_PATTERN,
            "description": "Node address such as screen/node or screen/node.child"
        })
    }
}
