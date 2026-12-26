use serde::{Deserialize, Deserializer, de};
use serde_json::Value;

pub use crate::event::EventEnvelope as IncomingEvent;

pub(crate) fn required_tag<'a>(raw: &'a Value, field: &'static str) -> serde_json::Result<&'a str> {
    let value = raw
        .get(field)
        .ok_or_else(|| de::Error::missing_field(field))?;
    value.as_str().ok_or_else(|| {
        de::Error::custom(format_args!(
            "OneBot event field `{field}` must be a string"
        ))
    })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Integer {
    Number(i64),
    String(String),
}

impl Integer {
    fn parse<E: de::Error>(self) -> Result<i64, E> {
        match self {
            Self::Number(value) => Ok(value),
            Self::String(value) => value.parse().map_err(|_| {
                E::invalid_value(
                    de::Unexpected::Str(&value),
                    &"a signed 64-bit integer string",
                )
            }),
        }
    }
}

pub(crate) fn deserialize_i64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    Integer::deserialize(deserializer)?.parse()
}

pub(crate) fn deserialize_optional_i64<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<i64>, D::Error> {
    Option::<Integer>::deserialize(deserializer)?
        .map(Integer::parse)
        .transpose()
}

pub(crate) fn deserialize_optional_nonzero_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<i64>, D::Error> {
    Ok(deserialize_optional_i64(deserializer)?.filter(|id| *id != 0))
}

pub(crate) fn deserialize_nonzero_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<i64>, D::Error> {
    let id = deserialize_i64(deserializer)?;
    Ok((id != 0).then_some(id))
}
