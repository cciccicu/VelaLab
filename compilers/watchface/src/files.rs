pub(crate) use velalab_images::files::{MAX_PNG, new_directory, parent, pixels, publish, read};
pub(crate) use velalab_watchface_format::files::{MAX_FACE, relative_name};

/// Paths are the final, case-folded names after image conversion.
pub(crate) fn check_file_tree(paths: &std::collections::HashSet<String>) -> anyhow::Result<()> {
    for path in paths {
        for (i, _) in path.match_indices('/') {
            anyhow::ensure!(
                !paths.contains(&path[..i]),
                "文件 {} 同时用作 {} 的目录",
                &path[..i],
                path
            );
        }
    }
    Ok(())
}
