pub(crate) fn valid(text: &str, max_bytes: usize) -> bool {
    if text.len() > max_bytes {
        return false;
    }
    let mut depth = 0usize;
    let mut quoted = false;
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' if quoted => {
                bytes.next();
            }
            b'"' => quoted = !quoted,
            b'[' | b'{' if !quoted => {
                depth += 1;
                if depth > 32 {
                    return false;
                }
            }
            b']' | b'}' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn nesting_and_byte_limits_are_inclusive() {
        for depth in [31, 32, 33] {
            let text = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
            assert_eq!(super::valid(&text, 100), depth <= 32);
        }
        for len in [63, 64, 65] {
            let text = format!("\"{}\"", "{".repeat(len - 2));
            assert_eq!(super::valid(&text, 64), len <= 64);
        }
        assert!(!super::valid("{bad}", 64));
    }
}
