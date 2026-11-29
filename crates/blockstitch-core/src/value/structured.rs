use super::{Evaluated, ExtOperator, StructuredValue, Value};
use serde_json::Value as Json;
use std::collections::BTreeMap;

pub(super) const OPERATORS: &[ExtOperator] = &[
    ExtOperator {
        kind: "RecordField",
        op: "RecordField",
        arity: 2,
        default_args: || vec![Value::text("field"), record_default()],
        eval: |args| {
            let (key, record) = record_args(args)?;
            let value = record
                .get(key)
                .ok_or_else(|| format!("record has no field {key:?}"))?;
            if value.is_null() {
                return Err(format!("record field {key:?} is null"));
            }
            to_evaluated(value)
        },
    },
    ExtOperator {
        kind: "RecordHasField",
        op: "RecordHasField",
        arity: 2,
        default_args: || vec![Value::text("field"), record_default()],
        eval: |args| {
            let (key, record) = record_args(args)?;
            Ok(Evaluated::Bool(record.contains_key(key)))
        },
    },
    ExtOperator {
        kind: "StructuredListItem",
        op: "StructuredListItem",
        arity: 2,
        default_args: || vec![Value::number(1.0), list_default()],
        eval: |args| {
            let Some([index, list]) = args.get(..2) else {
                return Err("supply an item position and a list value".into());
            };
            let list = items(list)?;
            let number = index.as_number()?;
            let at = crate::graph::list_index(number, list.len(), false)
                .ok_or_else(|| format!("item {number} is outside this list of {}", list.len()))?;
            let value = &list[at];
            if value.is_null() {
                return Err(format!("list item {} is null", at + 1));
            }
            to_evaluated(value)
        },
    },
    ExtOperator {
        kind: "StructuredListLength",
        op: "StructuredListLength",
        arity: 1,
        default_args: || vec![list_default()],
        eval: |args| {
            let list = args.first().ok_or("supply a list value")?;
            Ok(Evaluated::Number(items(list)?.len() as f64))
        },
    },
];

fn record_default() -> Value {
    Value::Structured {
        value: StructuredValue::Record(BTreeMap::new()),
    }
}

fn list_default() -> Value {
    Value::Structured {
        value: StructuredValue::List(Vec::new()),
    }
}

fn record_args(args: &[Evaluated]) -> Result<(&str, &BTreeMap<String, Json>), String> {
    let Some([key, record]) = args.get(..2) else {
        return Err("supply a field name and a record value".into());
    };
    let Evaluated::Text(key) = key else {
        return Err("a field name must be text".into());
    };
    let Evaluated::Structured(StructuredValue::Record(record)) = record else {
        return Err("expected a record value".into());
    };
    Ok((key, record))
}

fn items(value: &Evaluated) -> Result<&[Json], String> {
    match value {
        Evaluated::Structured(StructuredValue::List(items)) => Ok(items),
        _ => Err("expected a list value".into()),
    }
}

fn to_evaluated(value: &Json) -> Result<Evaluated, String> {
    Ok(match value {
        Json::Null => return Err("structured value is null".into()),
        Json::Bool(value) => Evaluated::Bool(*value),
        Json::String(value) => Evaluated::Text(value.clone()),
        Json::Array(values) => Evaluated::Structured(StructuredValue::List(values.clone())),
        Json::Object(fields) => Evaluated::Structured(StructuredValue::Record(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        )),
        Json::Number(value) => {
            const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;
            if value.as_u64().is_some_and(|n| n > MAX_SAFE_INTEGER)
                || value
                    .as_i64()
                    .is_some_and(|n| n.unsigned_abs() > MAX_SAFE_INTEGER)
            {
                return Err("integer exceeds the exact range: store identifiers as text".into());
            }
            Evaluated::Number(value.as_f64().ok_or("number is out of range")?)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Op;

    fn structured(json: &str) -> Value {
        Value::Structured {
            value: serde_json::from_str(json).unwrap(),
        }
    }

    fn op(name: &str, args: Vec<Value>) -> Value {
        Value::op(Op::from_name(name), args)
    }

    #[test]
    fn nested_cells_retain_numbers_booleans_and_structure() {
        let record = structured(r#"{"observations":[{"ready":true,"confidence":0.875}]}"#);
        let list = op("RecordField", vec![Value::text("observations"), record]);
        let len = op("StructuredListLength", vec![list.clone()]);
        let item = op("StructuredListItem", vec![Value::number(1.0), list]);
        let ready = op("RecordField", vec![Value::text("ready"), item.clone()]);
        let confidence = op("RecordField", vec![Value::text("confidence"), item]);
        assert_eq!(len.eval(), Ok(Evaluated::Number(1.0)));
        assert_eq!(ready.eval(), Ok(Evaluated::Bool(true)));
        let wire = serde_json::to_string(&confidence).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&wire).unwrap().eval(),
            Ok(Evaluated::Number(0.875))
        );
    }

    #[test]
    fn missing_null_and_wrong_shapes_have_distinct_outcomes() {
        let record = structured(r#"{"missing observation":null,"id":9007199254740993}"#);
        let field = |key: &str| vec![Value::text(key), record.clone()];
        assert_eq!(
            op("RecordHasField", field("gate")).eval(),
            Ok(Evaluated::Bool(false))
        );
        assert_eq!(
            op("RecordHasField", field("missing observation")).eval(),
            Ok(Evaluated::Bool(true))
        );
        assert!(
            op("RecordField", field("gate"))
                .eval()
                .unwrap_err()
                .contains("no field")
        );
        assert!(
            op("RecordField", field("missing observation"))
                .eval()
                .unwrap_err()
                .contains("is null")
        );
        assert!(
            op("RecordField", field("id"))
                .eval()
                .unwrap_err()
                .contains("exact range")
        );
        assert!(
            op("RecordField", vec![Value::text("gate"), Value::text("{}")])
                .eval()
                .is_err()
        );
        let list = |index| vec![Value::number(index), structured(r#"[false,null]"#)];
        assert_eq!(
            op("StructuredListItem", list(1.9)).eval(),
            Ok(Evaluated::Bool(false))
        );
        assert!(
            op("StructuredListItem", list(0.0))
                .eval()
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            op("StructuredListItem", list(2.0))
                .eval()
                .unwrap_err()
                .contains("is null")
        );
        assert!(
            op("StructuredListItem", list(3.0))
                .eval()
                .unwrap_err()
                .contains("outside")
        );
    }
}
