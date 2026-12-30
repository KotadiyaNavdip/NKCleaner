//! Things in a build folder that no build makes.

use crate::model::BlockReason;
use std::path::Path;

/// Why `target` must be kept because of what is in it.
pub fn reason_to_keep(target: &Path) -> Option<BlockReason> {
    // `dist` is often a worktree of the branch a website is published from.
    // Deeper down, repositories are dependencies that a tool checked out.
    if std::fs::symlink_metadata(target.join(".git")).is_ok() {
        return Some(BlockReason::OwnRepository);
    }
    // Solana makes the key of a program once, in `target/deploy`. Whoever loses
    // it can never update that program.
    let deploy = std::fs::read_dir(target.join("deploy")).ok()?;
    deploy
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with("-keypair.json"))
        .then_some(BlockReason::HoldsKeys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn keeps_worktrees_and_keys_only() {
        let t = tempfile::tempdir().unwrap();
        let at = |p: &str| {
            let p = t.path().join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "x").unwrap();
        };
        at("dist/.git");
        at("target/deploy/app-keypair.json");
        at("vendor/lib/.git/HEAD");
        at("build/deploy/app.so");
        let reason = |p: &str| reason_to_keep(&t.path().join(p));
        assert_eq!(reason("dist"), Some(BlockReason::OwnRepository));
        assert_eq!(reason("target"), Some(BlockReason::HoldsKeys));
        assert_eq!(reason("vendor"), None);
        assert_eq!(reason("build"), None);
    }
}
