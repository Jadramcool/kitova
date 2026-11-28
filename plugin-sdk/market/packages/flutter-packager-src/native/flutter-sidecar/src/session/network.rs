use super::*;

const MAX_NETWORK_BODY_BYTES: usize = 256 * 1024;

pub struct NetworkRuntime {
    pub isolate_id: Option<String>,
    pub logging_enabled: bool,
}

impl Session {
    pub fn network_profile(&self, updated_since: Option<u64>) -> Result<Value, String> {
        match self.fetch_network_profile(updated_since) {
            Ok(profile) => Ok(json!({
                "profile": profile,
                "recording": true,
            })),
            Err(first_error) => {
                self.reset_network_isolate();
                self.fetch_network_profile(updated_since)
                    .map(|profile| {
                        json!({
                            "profile": profile,
                            "recording": true,
                        })
                    })
                    .map_err(|second_error| {
                        if second_error == first_error {
                            second_error
                        } else {
                            format!("{first_error}；重试后：{second_error}")
                        }
                    })
            }
        }
    }

    pub fn network_request_detail(&self, request_id: &str) -> Result<Value, String> {
        let isolate_id = self.ensure_network_isolate()?;
        let mut detail = self.call_service(
            "ext.dart.io.getHttpProfileRequest",
            json!({
                "isolateId": isolate_id,
                "id": request_id,
            }),
            Duration::from_secs(30),
        )?;
        let mut truncated = false;
        truncated |= truncate_json_byte_array(&mut detail, "requestBody");
        truncated |= truncate_json_byte_array(&mut detail, "responseBody");
        Ok(json!({
            "detail": detail,
            "truncated": truncated,
            "limitBytes": MAX_NETWORK_BODY_BYTES,
        }))
    }

    pub fn clear_network_profile(&self) -> Result<Value, String> {
        let isolate_id = self.ensure_network_isolate()?;
        self.call_service(
            "ext.dart.io.clearHttpProfile",
            json!({"isolateId": isolate_id}),
            Duration::from_secs(15),
        )?;
        Ok(json!({"cleared": true}))
    }

    fn fetch_network_profile(&self, updated_since: Option<u64>) -> Result<Value, String> {
        let isolate_id = self.ensure_network_isolate()?;
        let enable_logging = !self
            .network
            .lock()
            .map_err(|_| "网络面板状态锁已中毒")?
            .logging_enabled;
        if enable_logging {
            self.call_service(
                "ext.dart.io.httpEnableTimelineLogging",
                json!({
                    "isolateId": isolate_id,
                    "enabled": true,
                }),
                Duration::from_secs(15),
            )?;
            self.network
                .lock()
                .map_err(|_| "网络面板状态锁已中毒")?
                .logging_enabled = true;
        }
        let mut params = json!({"isolateId": isolate_id});
        if let Some(updated_since) = updated_since {
            params["updatedSince"] = json!(updated_since);
        }
        self.call_service(
            "ext.dart.io.getHttpProfile",
            params,
            Duration::from_secs(30),
        )
    }

    fn ensure_network_isolate(&self) -> Result<String, String> {
        if let Some(isolate_id) = self
            .network
            .lock()
            .map_err(|_| "网络面板状态锁已中毒")?
            .isolate_id
            .clone()
        {
            return Ok(isolate_id);
        }
        let vm = self.call_service("getVM", json!({}), Duration::from_secs(15))?;
        let isolate_id = main_isolate_id(&vm)?;
        self.network
            .lock()
            .map_err(|_| "网络面板状态锁已中毒")?
            .isolate_id = Some(isolate_id.clone());
        Ok(isolate_id)
    }

    pub(super) fn reset_network_isolate(&self) {
        if let Ok(mut network) = self.network.lock() {
            network.isolate_id = None;
            network.logging_enabled = false;
        }
    }

    fn call_service(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let response = self.request(
            "callService",
            json!({
                "method": method,
                "params": params,
            }),
            timeout,
        )?;
        response
            .get("body")
            .cloned()
            .ok_or_else(|| format!("VM Service 调用 {method} 未返回 body"))
    }
}

fn main_isolate_id(vm: &Value) -> Result<String, String> {
    let isolates = vm
        .get("isolates")
        .and_then(Value::as_array)
        .ok_or("VM Service 未返回 isolate 列表")?;
    isolates
        .iter()
        .find(|isolate| isolate.get("name").and_then(Value::as_str) == Some("main"))
        .or_else(|| isolates.first())
        .and_then(|isolate| isolate.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "VM Service 没有可用的 main isolate".into())
}

fn truncate_json_byte_array(value: &mut Value, key: &str) -> bool {
    let Some(body) = value.get_mut(key).and_then(Value::as_array_mut) else {
        return false;
    };
    if body.len() <= MAX_NETWORK_BODY_BYTES {
        return false;
    }
    body.truncate(MAX_NETWORK_BODY_BYTES);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_main_isolate_for_http_profiling() {
        let vm = json!({
            "isolates": [
                {"id": "isolates/1", "name": "devtools"},
                {"id": "isolates/2", "name": "main"}
            ]
        });
        assert_eq!(main_isolate_id(&vm).unwrap(), "isolates/2");
    }

    #[test]
    fn truncates_large_http_profile_bodies() {
        let mut value = json!({
            "requestBody": vec![1; MAX_NETWORK_BODY_BYTES + 8],
            "responseBody": [1, 2, 3]
        });
        assert!(truncate_json_byte_array(&mut value, "requestBody"));
        assert!(!truncate_json_byte_array(&mut value, "responseBody"));
        assert_eq!(
            value["requestBody"].as_array().unwrap().len(),
            MAX_NETWORK_BODY_BYTES
        );
        assert_eq!(value["responseBody"].as_array().unwrap().len(), 3);
    }
}
