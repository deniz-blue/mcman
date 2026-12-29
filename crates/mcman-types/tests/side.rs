use mcman_types::Side;
use serde::{
    de::value::{Error, StrDeserializer},
    Deserialize,
};

#[test]
fn serde_and_from_str_read_the_same_names() {
    for name in ["client", "server", "both", "", "dedicated_server", "Client"] {
        let by_serde = Side::deserialize(StrDeserializer::<Error>::new(name)).ok();

        assert_eq!(by_serde, name.parse().ok(), "{name:?}");
    }
}
