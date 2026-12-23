use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GEO_IP_URL: &str = "https://get.geojs.io/v1/ip/geo.json";
const GEOCODE_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const WEATHER_TIMEOUT: Duration = Duration::from_secs(5);
const WEATHER_CACHE_TTL: Duration = Duration::from_secs(20 * 60);
const WEATHER_ERROR_RETRY: Duration = Duration::from_secs(2 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WeatherSettings {
    pub enabled: bool,
    pub city: String,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            city: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSnapshot {
    pub state: String,
    pub city: String,
    pub temperature_c: Option<f64>,
    pub feels_like_c: Option<f64>,
    pub temp_min_c: Option<f64>,
    pub temp_max_c: Option<f64>,
    pub humidity_percent: Option<u8>,
    pub wind_speed_kmh: Option<f64>,
    pub precipitation_probability: Option<u8>,
    pub condition: String,
    pub icon: String,
    pub is_day: bool,
    pub message: Option<String>,
    pub updated_at_ms: Option<u64>,
}

impl WeatherSnapshot {
    fn disabled() -> Self {
        Self {
            state: "disabled".into(),
            city: String::new(),
            temperature_c: None,
            feels_like_c: None,
            temp_min_c: None,
            temp_max_c: None,
            humidity_percent: None,
            wind_speed_kmh: None,
            precipitation_probability: None,
            condition: "已停用".into(),
            icon: "cloud".into(),
            is_day: true,
            message: Some("天气显示已关闭".into()),
            updated_at_ms: None,
        }
    }

    fn loading(city: &str) -> Self {
        Self {
            state: "loading".into(),
            city: city.to_string(),
            temperature_c: None,
            feels_like_c: None,
            temp_min_c: None,
            temp_max_c: None,
            humidity_percent: None,
            wind_speed_kmh: None,
            precipitation_probability: None,
            condition: "获取中".into(),
            icon: "cloud".into(),
            is_day: true,
            message: Some("正在同步天气数据".into()),
            updated_at_ms: None,
        }
    }

    fn error(city: &str, message: impl Into<String>) -> Self {
        Self {
            state: "error".into(),
            city: city.to_string(),
            temperature_c: None,
            feels_like_c: None,
            temp_min_c: None,
            temp_max_c: None,
            humidity_percent: None,
            wind_speed_kmh: None,
            precipitation_probability: None,
            condition: "暂不可用".into(),
            icon: "cloud".into(),
            is_day: true,
            message: Some(message.into()),
            updated_at_ms: Some(unix_timestamp_ms()),
        }
    }
}

struct WeatherState {
    settings: WeatherSettings,
    cache: WeatherSnapshot,
    cache_at: Option<Instant>,
    refreshing: bool,
    generation: u64,
}

#[derive(Clone)]
pub struct WeatherManager {
    state: Arc<Mutex<WeatherState>>,
}

impl WeatherManager {
    pub fn new() -> Self {
        let settings = WeatherSettings::default();
        let cache = WeatherSnapshot::loading(&settings.city);
        Self {
            state: Arc::new(Mutex::new(WeatherState {
                settings,
                cache,
                cache_at: None,
                refreshing: false,
                generation: 0,
            })),
        }
    }

    pub fn configure(&self, mut settings: WeatherSettings) {
        settings.city = settings.city.trim().to_string();
        if let Ok(mut guard) = self.state.lock() {
            if guard.settings == settings {
                return;
            }
            guard.generation = guard.generation.wrapping_add(1);
            guard.settings = settings.clone();
            guard.cache_at = None;
            guard.refreshing = false;
            guard.cache = if settings.enabled {
                WeatherSnapshot::loading(&settings.city)
            } else {
                WeatherSnapshot::disabled()
            };
        }
    }

    pub fn snapshot(&self, force: bool) -> WeatherSnapshot {
        let (should_refresh, settings, generation, current) = {
            let Ok(mut guard) = self.state.lock() else {
                return WeatherSnapshot::error("", "天气缓存锁失败");
            };
            if !guard.settings.enabled {
                return WeatherSnapshot::disabled();
            }
            let ttl = if guard.cache.state == "error" {
                WEATHER_ERROR_RETRY
            } else {
                WEATHER_CACHE_TTL
            };
            let expired = guard.cache_at.map(|at| at.elapsed() >= ttl).unwrap_or(true);
            let should_refresh = (force || expired) && !guard.refreshing;
            if should_refresh {
                guard.refreshing = true;
            }
            (
                should_refresh,
                guard.settings.clone(),
                guard.generation,
                guard.cache.clone(),
            )
        };

        if should_refresh {
            let state = Arc::clone(&self.state);
            std::thread::spawn(move || {
                let result = fetch_weather(&settings);
                if let Ok(mut guard) = state.lock() {
                    if guard.generation == generation {
                        match result {
                            Ok(snapshot) => {
                                guard.cache = snapshot;
                                guard.cache_at = Some(Instant::now());
                            }
                            Err(err) => {
                                if guard.cache.state != "ready" {
                                    guard.cache = WeatherSnapshot::error(&settings.city, err);
                                }
                                guard.cache_at = Some(Instant::now());
                            }
                        }
                        guard.refreshing = false;
                    }
                }
            });
        }

        current
    }
}

fn fetch_weather(settings: &WeatherSettings) -> Result<WeatherSnapshot, String> {
    let client = Client::builder()
        .timeout(WEATHER_TIMEOUT)
        .user_agent("Kitova-SysAI/1.5")
        .build()
        .map_err(|error| format!("天气客户端初始化失败: {error}"))?;

    let (lat, lon, resolved_city) = if settings.city.is_empty() {
        resolve_city_by_ip(&client)?
    } else {
        resolve_city_by_name(&client, &settings.city)?
    };

    let url = format!(
        "{FORECAST_URL}?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=1"
    );
    let response = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .map_err(|error| format!("天气请求失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("天气接口返回 HTTP {}", response.status().as_u16()));
    }
    let body = response
        .text()
        .map_err(|error| format!("读取天气响应失败: {error}"))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|error| format!("天气响应解析失败: {error}"))?;
    parse_forecast_response(&value, &resolved_city)
}

fn resolve_city_by_ip(client: &Client) -> Result<(f64, f64, String), String> {
    let response = client
        .get(GEO_IP_URL)
        .header("Accept", "application/json")
        .send()
        .map_err(|error| format!("IP 定位失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("IP 定位返回 HTTP {}", response.status().as_u16()));
    }
    let body = response
        .text()
        .map_err(|error| format!("读取 IP 定位失败: {error}"))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|error| format!("IP 定位解析失败: {error}"))?;
    let lat = parse_coord(value.get("latitude"))?;
    let lon = parse_coord(value.get("longitude"))?;
    let city = value
        .get("city")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .or_else(|| value.get("region").and_then(Value::as_str))
        .unwrap_or("本地")
        .trim()
        .to_string();
    Ok((lat, lon, city))
}

fn resolve_city_by_name(client: &Client, city: &str) -> Result<(f64, f64, String), String> {
    let encoded = percent_encode(city);
    let url = format!("{GEOCODE_URL}?name={encoded}&count=1&language=zh&format=json");
    let response = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .map_err(|error| format!("城市解析失败: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("城市解析返回 HTTP {}", response.status().as_u16()));
    }
    let body = response
        .text()
        .map_err(|error| format!("读取城市解析失败: {error}"))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|error| format!("城市解析响应失败: {error}"))?;
    let first = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .ok_or_else(|| format!("未找到城市：{city}"))?;
    let lat = parse_coord(first.get("latitude"))?;
    let lon = parse_coord(first.get("longitude"))?;
    let resolved = first
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(city)
        .trim()
        .to_string();
    Ok((lat, lon, resolved))
}

fn parse_forecast_response(value: &Value, city: &str) -> Result<WeatherSnapshot, String> {
    let current = value
        .get("current")
        .ok_or_else(|| "天气响应缺少 current 字段".to_string())?;
    let temperature_c = current.get("temperature_2m").and_then(Value::as_f64);
    let feels_like_c = current.get("apparent_temperature").and_then(Value::as_f64);
    let humidity_percent = current
        .get("relative_humidity_2m")
        .and_then(Value::as_f64)
        .map(|val| val.round().clamp(0.0, 100.0) as u8);
    let wind_speed_kmh = current.get("wind_speed_10m").and_then(Value::as_f64);
    let is_day = current.get("is_day").and_then(Value::as_i64).unwrap_or(1) != 0;
    let code = current
        .get("weather_code")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let (condition, icon) = wmo_weather_info(code, is_day);

    let daily = value.get("daily");
    let temp_max_c = daily
        .and_then(|item| item.get("temperature_2m_max"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_f64);
    let temp_min_c = daily
        .and_then(|item| item.get("temperature_2m_min"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_f64);
    let precipitation_probability = daily
        .and_then(|item| item.get("precipitation_probability_max"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_f64)
        .map(|val| val.round().clamp(0.0, 100.0) as u8);

    Ok(WeatherSnapshot {
        state: "ready".into(),
        city: city.to_string(),
        temperature_c,
        feels_like_c,
        temp_min_c,
        temp_max_c,
        humidity_percent,
        wind_speed_kmh,
        precipitation_probability,
        condition: condition.into(),
        icon: icon.into(),
        is_day,
        message: None,
        updated_at_ms: Some(unix_timestamp_ms()),
    })
}

fn parse_coord(value: Option<&Value>) -> Result<f64, String> {
    let val = value.ok_or_else(|| "缺少坐标".to_string())?;
    val.as_f64()
        .or_else(|| val.as_str().and_then(|text| text.parse::<f64>().ok()))
        .ok_or_else(|| "坐标格式无效".to_string())
}

fn wmo_weather_info(code: i64, is_day: bool) -> (&'static str, &'static str) {
    match code {
        0 => (
            if is_day { "晴" } else { "晴夜" },
            if is_day { "sun" } else { "moon" },
        ),
        1 | 2 => ("少云", if is_day { "partly-sun" } else { "partly-moon" }),
        3 => ("阴", "cloud"),
        45 | 48 => ("雾", "fog"),
        51 | 53 | 55 | 56 | 57 => ("毛毛雨", "rain"),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("雨", "rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("雪", "snow"),
        95 | 96 | 99 => ("雷雨", "storm"),
        _ => ("多云", "cloud"),
    }
}

fn percent_encode(input: &str) -> String {
    let mut output = String::with_capacity(input.len() * 3);
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(*byte as char);
            }
            b' ' => output.push_str("%20"),
            other => {
                output.push('%');
                output.push(hex_digit(other >> 4));
                output.push(hex_digit(other & 0x0f));
            }
        }
    }
    output
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

fn unix_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_utf8_city_names() {
        assert_eq!(percent_encode("Shanghai"), "Shanghai");
        assert_eq!(percent_encode("上海"), "%E4%B8%8A%E6%B5%B7");
        assert_eq!(percent_encode("New York"), "New%20York");
    }

    #[test]
    fn maps_wmo_codes_with_day_night() {
        assert_eq!(wmo_weather_info(0, true), ("晴", "sun"));
        assert_eq!(wmo_weather_info(0, false), ("晴夜", "moon"));
        assert_eq!(wmo_weather_info(63, true), ("雨", "rain"));
        assert_eq!(wmo_weather_info(95, false), ("雷雨", "storm"));
    }

    #[test]
    fn parses_open_meteo_forecast() {
        let payload = json!({
            "current": {
                "temperature_2m": 21.4,
                "apparent_temperature": 20.8,
                "relative_humidity_2m": 58,
                "wind_speed_10m": 11.2,
                "is_day": 1,
                "weather_code": 2
            },
            "daily": {
                "temperature_2m_max": [24.0],
                "temperature_2m_min": [16.5],
                "precipitation_probability_max": [15]
            }
        });
        let snapshot = parse_forecast_response(&payload, "上海").expect("forecast");
        assert_eq!(snapshot.state, "ready");
        assert_eq!(snapshot.city, "上海");
        assert_eq!(snapshot.condition, "少云");
        assert_eq!(snapshot.icon, "partly-sun");
        assert_eq!(snapshot.humidity_percent, Some(58));
        assert_eq!(snapshot.precipitation_probability, Some(15));
    }
}
