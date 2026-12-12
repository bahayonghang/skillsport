/// Same canonical version/variant syntax as 1.x isSafeCorrelationId.
/// Parsing permissive UUID formats would also accept invalid legacy row keys.
pub fn correlation_id(value: &str) -> Option<&str> {
    (value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            14 => matches!(byte, b'1'..=b'8'),
            19 => matches!(byte.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b'),
            _ => byte.is_ascii_hexdigit(),
        }))
    .then_some(value)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_canonical_correlation_ids_can_be_copied_or_followed() {
        let id = "65e8ecdf-c398-4ed7-a4a1-87f193f0dd25";
        assert_eq!(super::correlation_id(id), Some(id));
        for bad in [
            "legacy",
            "private.host",
            "65e8ecdf-c398-0ed7-a4a1-87f193f0dd25",
            "65e8ecdf-c398-4ed7-04a1-87f193f0dd25",
            "65e8ecdfc3984ed7a4a187f193f0dd25",
        ] {
            assert_eq!(super::correlation_id(bad), None);
        }
    }
}
