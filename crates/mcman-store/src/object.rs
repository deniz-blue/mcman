use serde::{Deserialize, Serialize};

use crate::ObjectKey;

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredObject {
    pub key: ObjectKey,
    pub size: u64,
}
