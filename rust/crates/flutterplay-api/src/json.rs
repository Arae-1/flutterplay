// SPDX-License-Identifier: GPL-3.0-or-later
//! Readers for `serde_json::Value` with the rules of `QJsonValue`.
//! A value of the wrong type gives the default value.
//! A number gives an integer only when it is a whole number in the range of the integer type.
//! The parsers of the answers use these readers. So a server answer gives the same record as in the C++ code.

use serde_json::{Map, Value};

pub(crate) type Object = Map<String, Value>;

static NULL: Value = Value::Null;

/// The value of a key, or null when the object has no such key (the "undefined" value of `QJsonValue`).
pub(crate) fn get<'a>(object: &'a Object, key: &str) -> &'a Value {
    object.get(key).unwrap_or(&NULL)
}

/// The text of a string value, else an empty text.
pub(crate) fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The object of an object value, else `None`.
pub(crate) fn object(value: &Value) -> Option<&Object> {
    value.as_object()
}

static EMPTY_OBJECT: std::sync::LazyLock<Object> = std::sync::LazyLock::new(Object::new);

/// The object of an object value, else an empty object.
pub(crate) fn object_or_empty(value: &Value) -> &Object {
    value.as_object().unwrap_or(&EMPTY_OBJECT)
}

/// The items of an array value, else no items.
pub(crate) fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn boolean(value: &Value) -> bool {
    value.as_bool().unwrap_or(false)
}

/// The number as a double, else 0. Integers of any size give their nearest double.
pub(crate) fn double(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.0)
}

/// The number, or `None` when the value is not a number.
pub(crate) fn optional_double(value: &Value) -> Option<f64> {
    value.as_f64()
}

/// A double as an integer of 64 bit, when it is a whole number in the range.
fn whole_i64(number: f64) -> Option<i64> {
    // 2^63 is the first double that is not in the range of i64.
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&number) {
        let integer = number as i64;
        if integer as f64 == number {
            return Some(integer);
        }
    }
    None
}

/// The value as an integer of 64 bit when it is a whole number in the range.
pub(crate) fn try_integer(value: &Value) -> Option<i64> {
    let number = value.as_number()?;
    if let Some(integer) = number.as_i64() {
        return Some(integer);
    }
    // A number that does not fit in i64 (a big integer, a fraction, or a real number) is a double in Qt.
    number.as_f64().and_then(whole_i64)
}

/// The value as an integer of 64 bit: a whole number in the range, else 0.
pub(crate) fn integer(value: &Value) -> i64 {
    try_integer(value).unwrap_or(0)
}

/// The value as an integer of 32 bit when it is a whole number in the range.
pub(crate) fn try_int(value: &Value) -> Option<i32> {
    try_integer(value).and_then(|integer| i32::try_from(integer).ok())
}

/// The value as an integer of 32 bit: a whole number in the range, else 0.
pub(crate) fn int(value: &Value) -> i32 {
    try_int(value).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The values that `QJsonValue` gave in a probe of the C++ code (Qt 6.11.2): (JSON, toInt, toInteger).
    #[test]
    fn numbers_follow_qjsonvalue() {
        let rows: [(&str, i32, i64); 14] = [
            ("5", 5, 5),
            ("5.0", 5, 5),
            ("5.5", 0, 0),
            ("-3", -3, -3),
            ("3000000000", 0, 3_000_000_000),
            ("9223372036854775807", 0, 9_223_372_036_854_775_807),
            ("1e30", 0, 0),
            ("18446744073709551615", 0, 0),
            ("-2147483649", 0, -2_147_483_649),
            ("2147483647", 2_147_483_647, 2_147_483_647),
            ("1e2", 100, 100),
            ("-0.0", 0, 0),
            ("4294967296.0", 0, 4_294_967_296),
            ("9223372036854775808.0", 0, 0),
        ];
        for (text, expected_int, expected_integer) in rows {
            let value: Value = serde_json::from_str(text).unwrap();
            assert_eq!(int(&value), expected_int, "toInt of {text}");
            assert_eq!(integer(&value), expected_integer, "toInteger of {text}");
        }
        let smallest: Value = serde_json::from_str("-9223372036854775808").unwrap();
        assert_eq!(integer(&smallest), i64::MIN);
    }

    #[test]
    fn other_types_give_defaults() {
        for value in [json!("x"), json!(true), Value::Null] {
            assert_eq!(int(&value), 0);
            assert_eq!(integer(&value), 0);
            assert_eq!(double(&value), 0.0);
        }
        assert_eq!(string(&json!(5)), "");
        assert!(!boolean(&json!(1)));
        assert!(optional_double(&json!("1")).is_none());
    }
}
