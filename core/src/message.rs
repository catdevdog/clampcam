//! JSON 메시지.

use serde::{Deserialize, Serialize};

use crate::identity::Id;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcHello {
    pub protocol: u32,
    pub role: String,
    pub name: String,
    pub app: String,
    /// 인증서의 지문. 경로가 바뀌어도 폰이 같은 PC인지 알아봄.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    /// 등록만 하고 끊음.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pair: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneHello {
    pub protocol: u32,
    pub role: String,
    pub name: String,
    pub app: String,
    pub lenses: Vec<Lens>,
    /// 인증서의 지문.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    /// QR 코드를 본 폰이라는 증거. 등록할 때만 옴.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lens {
    pub id: String,
    pub facing: String,
    pub zoom_min: f32,
    pub zoom_max: f32,
    pub sizes: Vec<(u32, u32)>,
    pub max_fps: u32,
    pub torch: bool,
    /// 노출 범위. 바꿀 수 없으면 둘 다 0.
    #[serde(default)]
    pub ev_min: f32,
    #[serde(default)]
    pub ev_max: f32,
    #[serde(default)]
    pub focus_lock: bool,
    #[serde(default)]
    pub wb_lock: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub lens: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Set {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_lock: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wb_lock: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torch: Option<bool>,
}

/// PC → 폰
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Command {
    Start(Start),
    Stop,
    Set(Set),
    Keyframe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub streaming: bool,
    pub lens: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub zoom: f32,
    #[serde(default)]
    pub ev: f32,
    #[serde(default)]
    pub focus_lock: bool,
    #[serde(default)]
    pub wb_lock: bool,
    #[serde(default)]
    pub torch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    /// 0~100.
    pub level: u8,
    /// 다 충전되어 꽂혀 있을 때도 `true`.
    pub charging: bool,
}

/// 폰 → PC
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Event {
    State(State),
    Battery(Battery),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorMessage {
    pub code: String,
    pub message: String,
}
