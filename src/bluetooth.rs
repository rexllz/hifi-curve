//! Display the negotiated transport codec. Never infer a source-file
//! encoding from it or treat an arbitrary node property as a label.
pub fn codec(value: &str) -> Option<String> {
    let name = value.trim();
    (!name.is_empty()
        && name.len() <= 48
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b)))
    .then(|| name.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_unfamiliar_transport_identifiers_but_no_free_text() {
        assert_eq!(codec("abc_x.3+ll").as_deref(), Some("ABC_X.3+LL"));
        assert_eq!(codec(""), None);
        assert_eq!(codec("aac\npretend output"), None);
        assert_eq!(codec("private/path"), None);
        assert_eq!(codec(&"x".repeat(80)), None);
    }
}
