//! The rules for a logical game path: which paths are accepted and the one form used to look them
//! up. Everything that names a game file goes through [`normalize`].

/// Build the case-insensitive logical path key used for LiveCPK lookup.
pub fn normalize(path: &str) -> Option<String> {
    if path.contains(['\0', ':']) {
        return None;
    }
    let path = path.strip_prefix(['/', '\\']).unwrap_or(path);
    if path.starts_with(['/', '\\']) {
        return None;
    }
    let mut components = Vec::new();
    for component in path.split(['/', '\\']) {
        match component {
            ".." => return None,
            "" | "." => continue,
            _ => components.push(component),
        }
    }
    if components.is_empty() {
        return None;
    }
    Some(components.join("/").to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths() {
        for path in [
            "common/etc/foo.bin",
            "\\COMMON\\Etc\\FOO.BIN",
            "/Common//./Etc\\foo.bin",
        ] {
            assert_eq!(normalize(path).as_deref(), Some("common/etc/foo.bin"));
        }
        assert_eq!(normalize("BÜHNE.bin").as_deref(), Some("bühne.bin"));
    }

    #[test]
    fn rejects_invalid_paths() {
        for path in [
            "",
            ".",
            "/",
            "\\",
            "//server/share",
            "\\\\server\\share",
            "/\\server/share",
            "C:/file",
            "c:file",
            "/D:\\file",
            "common/../file",
            "../file",
            "common\\..\\file",
            "file\0.bin",
            "file:stream",
        ] {
            assert_eq!(normalize(path), None, "{path:?}");
        }
    }
}
