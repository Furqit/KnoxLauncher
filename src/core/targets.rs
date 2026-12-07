use std::path::Path;

use crate::model::Target;

#[must_use]
pub fn discover(cache_dir: &Path) -> Vec<Target> {
    let path = cache_dir.join("mods/default.txt");
    path.is_file().then_some(Target { path }).into_iter().collect()
}
