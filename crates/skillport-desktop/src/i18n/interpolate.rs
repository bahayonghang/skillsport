//! i18next `{{var}}` interpolation (the subset `build.rs` admits).

/// Replace each `{{ name }}` in `template` with the first matching value in
/// `args`. Whitespace inside the braces is ignored. A placeholder without an
/// argument stays as written (i18next `skipOnVariables`), and inserted values
/// are never interpolated again.
pub fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let placeholder = &rest[start..start + 2 + end + 2];
        let name = after[..end].trim();
        out.push_str(&rest[..start]);
        match args.iter().find(|(arg, _)| *arg == name) {
            Some((_, value)) if !name.is_empty() => out.push_str(value),
            _ => out.push_str(placeholder),
        }
        rest = &rest[placeholder.len() + start..];
    }
    out.push_str(rest);
    out
}
