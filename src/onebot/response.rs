use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiStatus {
    Ok,
    Async,
    Failed,

    Unknown(String),
}

impl ApiStatus {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok)
    }
}

impl std::fmt::Display for ApiStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Ok => "ok",
            Self::Async => "async",
            Self::Failed => "failed",
            Self::Unknown(status) => status,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ApiResponse {
    pub status: ApiStatus,
    pub retcode: i32,

    pub data: Value,

    pub echo: Option<String>,

    pub raw_echo: Option<Value>,
    pub wording: Option<String>,
    pub message: Option<String>,

    pub extra: Map<String, Value>,
}

impl ApiResponse {
    pub fn parse(value: &Value) -> Result<Self> {
        let object = value
            .as_object()
            .ok_or_else(|| Error::InvalidResponse("API 响应应为 JSON 对象".into()))?;
        let status = parse_status(object.get("status"))?;
        let retcode = object
            .get("retcode")
            .and_then(Value::as_i64)
            .and_then(|code| i32::try_from(code).ok())
            .ok_or_else(|| Error::InvalidResponse("API 响应缺少有效的 i32 retcode".into()))?;

        let raw_echo = object.get("echo").cloned();
        let echo = raw_echo.as_ref().and_then(Value::as_str).map(str::to_owned);
        let wording = object
            .get("wording")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let message = object
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let extra = object
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "status" | "retcode" | "data" | "echo"))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();

        Ok(Self {
            status,
            retcode,
            data: object.get("data").cloned().unwrap_or(Value::Null),
            echo,
            raw_echo,
            wording,
            message,
            extra,
        })
    }

    pub fn is_ok(&self) -> bool {
        self.status.is_ok() && self.retcode == 0
    }

    pub fn is_accepted(&self) -> bool {
        self.status == ApiStatus::Async && self.retcode == 1
    }

    pub fn into_data(self) -> Result<Value> {
        if self.is_ok() {
            return Ok(self.data);
        }
        if self.is_accepted() {
            return Err(Error::ApiAccepted {
                retcode: self.retcode,
            });
        }
        if let ApiStatus::Unknown(status) = &self.status {
            return Err(Error::InvalidResponse(format!(
                "API 响应的 status 未知: {status:?} (retcode={})",
                self.retcode
            )));
        }

        let message = [
            self.wording.as_deref(),
            self.message.as_deref(),
            self.extra.get("msg").and_then(Value::as_str),
        ]
        .into_iter()
        .flatten()
        .find(|message| !message.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| match &self.data {
            Value::Null => "协议端未返回错误说明".into(),
            Value::String(message) => message.clone(),
            data => data.to_string(),
        });

        Err(Error::ApiFailed {
            status: self.status,
            retcode: self.retcode,
            message,
        })
    }

    pub fn data_as<T: DeserializeOwned>(self) -> Result<T> {
        serde_json::from_value(self.into_data()?)
            .map_err(|err| Error::InvalidResponse(format!("API 响应 data 格式错误: {err}")))
    }
}

fn parse_status(value: Option<&Value>) -> Result<ApiStatus> {
    match value {
        Some(Value::String(status)) if !status.trim().is_empty() => Ok(match status.as_str() {
            "ok" => ApiStatus::Ok,
            "async" => ApiStatus::Async,
            "failed" => ApiStatus::Failed,
            other => ApiStatus::Unknown(other.to_owned()),
        }),

        Some(Value::Number(status)) if status.is_i64() || status.is_u64() => {
            Ok(match status.as_i64() {
                Some(0) => ApiStatus::Ok,
                Some(1) => ApiStatus::Async,
                _ => ApiStatus::Failed,
            })
        }
        _ => Err(Error::InvalidResponse("API 响应缺少有效的 status".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_provider_metadata() {
        let reply = ApiResponse::parse(&json!({
            "status": "ok",
            "retcode": 0,
            "data": {"online": true},
            "echo": {"request": 1},
            "provider": {"latency": 5},
        }))
        .unwrap();
        assert!(reply.is_ok());
        assert_eq!(reply.echo, None);
        assert_eq!(reply.raw_echo, Some(json!({"request": 1})));
        assert_eq!(reply.extra["provider"]["latency"], 5);
        assert_eq!(reply.into_data().unwrap(), json!({"online": true}));
    }

    #[test]
    fn handles_provider_failures_even_if_the_status_is_ok() {
        for (status, retcode) in [("ok", 1200), ("failed", 0), ("async", 1200)] {
            let reply = ApiResponse::parse(&json!({
                "status": status,
                "retcode": retcode,
                "wording": "",
                "message": "群不存在",
                "echo": "request-1",
            }))
            .unwrap();
            assert!(!reply.is_ok());
            assert_eq!(reply.echo.as_deref(), Some("request-1"));
            assert!(matches!(
                reply.into_data(),
                Err(Error::ApiFailed { retcode: code, message, .. })
                    if code == retcode && message == "群不存在"
            ));
        }
    }

    #[test]
    fn async_is_accepted_without_reporting_completion() {
        for status in [json!("async"), json!(1)] {
            let reply = ApiResponse::parse(&json!({"status": status, "retcode": 1})).unwrap();
            assert!(!reply.is_ok());
            assert!(reply.is_accepted());
            assert!(matches!(
                reply.into_data(),
                Err(Error::ApiAccepted { retcode: 1 })
            ));
        }
        let reply = ApiResponse::parse(&json!({"status": 0, "retcode": 0})).unwrap();
        assert_eq!(reply.into_data().unwrap(), Value::Null);
    }

    #[test]
    fn rejects_malformed_envelopes_and_payloads() {
        for value in [
            json!([]),
            json!({"retcode": 0}),
            json!({"status": "ok"}),
            json!({"status": true, "retcode": 0}),
            json!({"status": "ok", "retcode": "0"}),
            json!({"status": "ok", "retcode": 4_294_967_296_i64}),
        ] {
            assert!(matches!(
                ApiResponse::parse(&value),
                Err(Error::InvalidResponse(_))
            ));
        }
        let reply = ApiResponse::parse(&json!({"status": "other", "retcode": 0})).unwrap();
        assert_eq!(reply.status, ApiStatus::Unknown("other".into()));
        assert!(matches!(reply.into_data(), Err(Error::InvalidResponse(_))));
        let reply = ApiResponse::parse(&json!({"status": "ok", "retcode": 0, "data": {}})).unwrap();
        assert!(matches!(
            reply.data_as::<Vec<Value>>(),
            Err(Error::InvalidResponse(_))
        ));
    }
}
