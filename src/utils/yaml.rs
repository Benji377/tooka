//! YAML helpers.
//!
//! Wraps `serde_saphyr` so every YAML file Tooka reads and writes is treated
//! the same way.
//!
//! Long strings (such as paths) are kept as plain one-line scalars instead of
//! folded `>-` blocks, which keeps config and rule files easy to edit by hand
//! and close to the format written by earlier Tooka versions.

use serde::{Serialize, de::DeserializeOwned};
use serde_saphyr::{Error, Options, SerializeError, SerializerOptions};

fn options() -> SerializerOptions {
    let mut options = SerializerOptions::default();
    options.prefer_block_scalars = false;
    options
}

/// Serializes `value` to a YAML string.
pub fn to_string<T: Serialize>(value: &T) -> Result<String, SerializeError> {
    serde_saphyr::to_string_with_options(value, options())
}

/// Reads a value from a YAML string.
///
/// Quoted numbers and booleans (`priority: "1"`) are accepted, which
/// serde-saphyr 3 rejects by default. This does not reach the fields of an
/// [`Action`](crate::rules::rule::Action): serde buffers internally tagged
/// enums, so `trash: "false"` is an error there (and always was).
pub fn from_str<T: DeserializeOwned>(yaml: &str) -> Result<T, Error> {
    let mut options = Options::default();
    options.coerce_quoted_scalars = true;
    serde_saphyr::from_str_with_options(yaml, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Sample {
        path: String,
        items: Vec<String>,
    }

    #[test]
    fn long_strings_stay_plain_and_round_trip() {
        let sample = Sample {
            path: format!("/home/user/{}/some folder/file.txt", "a".repeat(120)),
            items: vec!["pdf".into()],
        };
        let yaml = to_string(&sample).unwrap();
        assert!(!yaml.contains(">-"), "unexpected folded scalar:\n{yaml}");
        assert_eq!(
            yaml.lines().count(),
            3,
            "expected one line per value:\n{yaml}"
        );
        let back: Sample = from_str(&yaml).unwrap();
        assert_eq!(back, sample);
    }

    #[test]
    fn quoted_numbers_and_booleans_are_accepted() {
        let rule: crate::rules::rule::Rule = from_str(
            "id: r\nname: R\nenabled: \"true\"\npriority: \"3\"\nwhen:\n  size_kb: {min: '5'}\nthen:\n- action: skip\n",
        )
        .unwrap();
        assert!(rule.enabled);
        assert_eq!(rule.priority, 3);
        assert_eq!(rule.when.size_kb.unwrap().min, Some(5));
    }

    #[test]
    fn quoted_booleans_inside_actions_are_errors() {
        use crate::rules::rule::Action;

        for yaml in [
            "action: delete\ntrash: \"false\"\n",
            "action: move\nto: /x\npreserve_structure: \"true\"\n",
        ] {
            assert!(from_str::<Action>(yaml).is_err(), "{yaml}");
        }
    }
}
