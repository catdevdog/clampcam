//! Kotlin과 같은 테스트 데이터를 사용.

use clampcam_core::frame::{read_frame, write_frame, Frame};
use clampcam_core::message::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../protocol/vectors.json")).unwrap()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn binary_frames() {
    for v in vectors()["binary"].as_array().unwrap() {
        let frame = Frame {
            kind: v["kind"].as_u64().unwrap() as u8,
            flags: v["flags"].as_u64().unwrap() as u8,
            payload: unhex(v["payload"].as_str().unwrap()),
        };
        let bytes = unhex(v["frame"].as_str().unwrap());
        let mut out = Vec::new();
        write_frame(&mut out, &frame).unwrap();
        assert_eq!(out, bytes, "{}", v["name"]);
        assert_eq!(read_frame(&mut &bytes[..]).unwrap(), Some(frame), "{}", v["name"]);
    }
}

fn same<T: DeserializeOwned + Serialize>(json: &Value) -> Value {
    serde_json::to_value(serde_json::from_value::<T>(json.clone()).unwrap()).unwrap()
}

/// f32를 거치며 생기는 오차를 무시하고 비교.
fn close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| close(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| close(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn json_messages_survive_a_round_trip() {
    for v in vectors()["json"].as_array().unwrap() {
        let json = &v["json"];
        let back = match v["as"].as_str().unwrap() {
            "pc_hello" => same::<PcHello>(json),
            "phone_hello" => same::<PhoneHello>(json),
            "command" => same::<Command>(json),
            "event" => same::<Event>(json),
            "error" => same::<ErrorMessage>(json),
            other => panic!("{other}"),
        };
        assert!(close(json, &back), "{}: {json} != {back}", v["name"]);
    }
}
