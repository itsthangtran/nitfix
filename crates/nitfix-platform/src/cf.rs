//! CoreFoundation property lists as JSON.

use anyhow::{Result, anyhow, bail};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, Type};
use serde_json::{Map, Number, Value};

pub fn to_json(value: &CFType) -> Result<Value> {
    if let Some(text) = value.downcast_ref::<CFString>() {
        return Ok(Value::String(text.to_string()));
    }
    if let Some(flag) = value.downcast_ref::<CFBoolean>() {
        return Ok(Value::Bool(flag.as_bool()));
    }
    if let Some(number) = value.downcast_ref::<CFNumber>() {
        if number.is_float_type() {
            let float = number.as_f64().ok_or_else(|| anyhow!("unreadable number"))?;
            return Number::from_f64(float).map(Value::Number).ok_or_else(|| anyhow!("number is not finite"));
        }
        return number.as_i64().map(Value::from).ok_or_else(|| anyhow!("number is too large"));
    }
    if let Some(array) = value.downcast_ref::<CFArray>() {
        // SAFETY: Property list containers only hold CF objects, and the generic type changes no
        // layout. The reference lives no longer than `value`.
        let array = unsafe { &*(&raw const *array).cast::<CFArray<CFType>>() };
        return array.iter().map(|item| to_json(&item)).collect::<Result<_>>().map(Value::Array);
    }
    if let Some(dictionary) = value.downcast_ref::<CFDictionary>() {
        // SAFETY: As for the array, and the keys of a property list are strings.
        let dictionary = unsafe { &*(&raw const *dictionary).cast::<CFDictionary<CFString, CFType>>() };
        let (keys, values) = dictionary.to_vecs();
        let mut map = Map::with_capacity(keys.len());
        for (key, value) in keys.iter().zip(&values) {
            map.insert(key.to_string(), to_json(value)?);
        }
        return Ok(Value::Object(map));
    }
    bail!("dates and raw data are not supported")
}

pub fn from_json(value: &Value) -> Result<CFRetained<CFType>> {
    Ok(match value {
        Value::Null => bail!("a property list cannot hold null"),
        Value::Bool(flag) => {
            let flag: &CFType = CFBoolean::new(*flag);
            flag.retain()
        }
        Value::Number(number) => match (number.as_i64(), number.as_f64()) {
            (Some(int), _) => CFNumber::new_i64(int).into(),
            (None, Some(float)) => CFNumber::new_f64(float).into(),
            (None, None) => bail!("number is out of range"),
        },
        Value::String(text) => CFString::from_str(text).into(),
        Value::Array(items) => {
            let items = items.iter().map(from_json).collect::<Result<Vec<_>>>()?;
            // SAFETY: Every CF object is a `CFType`, and the array retains its items.
            unsafe { CFRetained::cast_unchecked(CFArray::from_retained_objects(&items)) }
        }
        Value::Object(map) => {
            let keys: Vec<_> = map.keys().map(|key| CFString::from_str(key)).collect();
            let values = map.values().map(from_json).collect::<Result<Vec<_>>>()?;
            let dictionary = CFDictionary::from_slices(
                &keys.iter().map(|key| &**key).collect::<Vec<_>>(),
                &values.iter().map(|value| &**value).collect::<Vec<_>>(),
            );
            // SAFETY: Every CF object is a `CFType`, and the dictionary retains its keys and values.
            unsafe { CFRetained::cast_unchecked(dictionary) }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_survives_a_round_trip() -> Result<()> {
        let value = json!({"flag": true, "count": 3, "ratio": 0.5, "list": ["a", 1, false], "nested": {"k": "v"}});
        assert_eq!(to_json(&*from_json(&value)?)?, value);
        Ok(())
    }

    #[test]
    fn null_is_rejected() {
        assert!(from_json(&json!({"a": null})).is_err());
    }
}
