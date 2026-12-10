//! Order-keeping JSON re-flow. serde_json (without `preserve_order`) sorts keys, so it is
//! only used to validate; the output is rebuilt in one pass that copies string and
//! number/literal tokens verbatim and rewrites just the whitespace between tokens.
//! Neither input nor output is logged.

/// Re-indents `text` with `indent` spaces per level (`None` = minified). Returns `None`
/// when the text isn't valid JSON or its top level isn't an object or array.
pub fn reflow(text: &str, indent: Option<usize>) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(_)) | Ok(serde_json::Value::Array(_)) => {}
        _ => return None,
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    let newline = |out: &mut String, depth: usize| {
        if let Some(n) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', n * depth));
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '"' => {
                out.push('"');
                i += 1;
                while i < chars.len() {
                    let s = chars[i];
                    out.push(s);
                    i += 1;
                    if s == '\\' && i < chars.len() {
                        out.push(chars[i]);
                        i += 1;
                    } else if s == '"' {
                        break;
                    }
                }
            }
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                out.push(c);
                if j < chars.len() && chars[j] == close {
                    out.push(close);
                    i = j + 1;
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                    i += 1;
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
                i += 1;
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
                i += 1;
            }
            ':' => {
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                i += 1;
            }
            _ => {
                while i < chars.len()
                    && !chars[i].is_whitespace()
                    && !matches!(chars[i], ',' | ':' | '[' | ']' | '{' | '}' | '"')
                {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_keeps_order_and_numbers() {
        assert_eq!(
            reflow(r#"{"b":1,"a":[1.0,-0,1e3],"c":{}}"#, Some(2)).unwrap(),
            "{\n  \"b\": 1,\n  \"a\": [\n    1.0,\n    -0,\n    1e3\n  ],\n  \"c\": {}\n}"
        );
    }

    #[test]
    fn minify() {
        assert_eq!(reflow("{\n  \"x\" : [ ]\n}", None).unwrap(), r#"{"x":[]}"#);
    }

    #[test]
    fn strings_are_byte_for_byte() {
        let min = r#"{"s":"a, b: {c} [d] \"q\" \\ é é"}"#;
        let pretty = reflow(min, Some(2)).unwrap();
        assert_eq!(reflow(&pretty, None).unwrap(), min);
    }

    #[test]
    fn nested_empties_top_array_and_trailing_backslash() {
        assert_eq!(reflow("[[],{}]", Some(2)).unwrap(), "[\n  [],\n  {}\n]");
        assert_eq!(reflow("[1,[2]]", Some(2)).unwrap(), "[\n  1,\n  [\n    2\n  ]\n]");
        let min = r#"{"a":"x\\"}"#;
        let pretty = reflow(min, Some(2)).unwrap();
        assert_eq!(pretty, "{\n  \"a\": \"x\\\\\"\n}");
        assert_eq!(reflow(&pretty, None).unwrap(), min);
    }

    #[test]
    fn duplicate_keys_kept() {
        assert_eq!(reflow(r#"{"a":1,"a":2}"#, None).unwrap(), r#"{"a":1,"a":2}"#);
    }

    #[test]
    fn bom_dropped_and_invalid_rejected() {
        assert_eq!(reflow("\u{feff}[1]", None).unwrap(), "[1]");
        assert_eq!(reflow("[1,", Some(2)), None);
        assert_eq!(reflow("42", Some(2)), None);
    }
}
