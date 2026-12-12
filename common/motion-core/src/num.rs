//! Serde helpers for numbers that the web writes as integers.
//!
//! The web stores frames, sizes and so on as JSON numbers; `JSON.stringify(25)` is `25`, never `25.0`. The engine
//! keeps every such number as an `f64`, and writes it back as an integer when it is whole, so a document read and
//! written again is value-identical to what the server stored (a `serde_json::Value` compares `25` and `25.0` as
//! different numbers).

use serde::{Deserialize, Deserializer, Serializer};

fn whole(v: f64) -> Option<i64> {
    // 2^53: the range in which every integer is exactly an f64.
    (v.is_finite() && v.fract() == 0.0 && v.abs() < 9.007_199_254_740_992e15).then_some(v as i64)
}

/// `#[serde(with = "num")]`: an `f64` written as an integer when whole.
pub fn serialize<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    match whole(*v) {
        Some(i) => s.serialize_i64(i),
        None => s.serialize_f64(*v),
    }
}

pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    f64::deserialize(d)
}

/// `#[serde(with = "num::opt")]` for an `Option<f64>`.
pub mod opt {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => super::serialize(v, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
        Option::<f64>::deserialize(d)
    }
}
