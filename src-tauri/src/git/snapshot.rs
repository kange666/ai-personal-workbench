//! 同一次读取获得分支、暂存内容及文件状态。避免多次启动 Git 拼出不同时刻的快照。
use super::{
    bounded_command_output, changed_file_label, git_output, sanitized_git_error, GitChangedFile,
    GIT_READ_TIMEOUT,
};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Default)]
pub(super) struct Snapshot {
    pub branch: String,
    pub head: String,
    pub upstream: String,
    pub ahead: i64,
    pub behind: i64,
    pub has_stash: bool,
    pub files: Vec<GitChangedFile>,
    pub renamed: HashMap<String, String>,
    pub unmerged: bool,
    pub revision: String,
}

impl Snapshot {
    pub fn read(path: &str) -> Result<Self, String> {
        let output = git_output(&[
            "--no-optional-locks",
            "-C",
            path,
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--ahead-behind",
            "--show-stash",
            "--untracked-files=all",
        ])?;
        Self::parse(&output)
    }

    fn parse(raw: &str) -> Result<Self, String> {
        let mut result = Self::default();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        let mut rows = raw.split('\0').filter(|s| !s.is_empty());
        const INVALID: &str = "Git 状态不完整，请刷新后重新核对文件。";
        while let Some(row) = rows.next() {
            if let Some(header) = row.strip_prefix("# ") {
                if let Some((key, value)) = header.split_once(' ') {
                    match key {
                        "branch.oid" => result.head = value.into(),
                        "branch.head" => result.branch = value.into(),
                        "branch.upstream" => result.upstream = value.into(),
                        "branch.ab" => {
                            let (a, b) = value.split_once(' ').ok_or(INVALID)?;
                            result.ahead =
                                a.trim_start_matches('+').parse().map_err(|_| INVALID)?;
                            result.behind =
                                b.trim_start_matches('-').parse().map_err(|_| INVALID)?;
                        }
                        "stash" => result.has_stash = value != "0",
                        _ => {}
                    }
                }
                continue;
            }
            let (index, worktree, path) = if let Some(path) = row.strip_prefix("? ") {
                ('?', '?', path)
            } else {
                // -z 格式的最后一列是原始文件名，可能含空格、换行或 Git 通配符。
                let n = match row.as_bytes()[0] {
                    b'1' => 9,
                    b'2' => 10,
                    b'u' => 11,
                    _ => return Err(INVALID.into()),
                };
                let parts: Vec<_> = row.splitn(n, ' ').collect();
                if parts.len() != n || parts[1].len() != 2 {
                    return Err(INVALID.into());
                }
                let state = |b: u8| if b == b'.' { ' ' } else { b as char };
                let index = state(parts[1].as_bytes()[0]);
                let worktree = state(parts[1].as_bytes()[1]);
                let path = parts[n - 1];
                if n == 11 {
                    result.unmerged = true;
                }
                if n == 10 {
                    let original = rows.next().ok_or(INVALID)?;
                    if index == 'R' {
                        result.renamed.insert(path.into(), original.into());
                        original.hash(&mut hash);
                    }
                }
                if index != ' ' {
                    // 仅索引状态、文件模式和完整对象 ID 参与核验，编辑工作区不影响已暂存快照。
                    (path, index, parts[4], parts[7]).hash(&mut hash);
                }
                (index, worktree, path)
            };
            if path.is_empty() {
                return Err(INVALID.into());
            }
            result.files.push(GitChangedFile {
                path: path.into(),
                index_status: index.to_string(),
                worktree_status: worktree.to_string(),
                label: changed_file_label(index, worktree),
            });
        }
        if result.head.is_empty() || result.branch.is_empty() {
            return Err(INVALID.into());
        }
        (&result.branch, &result.head).hash(&mut hash);
        result.revision = format!("{:016x}", hash.finish());
        if result.branch == "(detached)" {
            result.branch.clear();
        }
        Ok(result)
    }

    pub fn verify(&self, expected: Option<&str>) -> Result<(), String> {
        if self.unmerged {
            return Err("有未解决的冲突，请先处理并重新暂存冲突文件。".into());
        }
        if expected.is_some_and(|v| v != self.revision) {
            return Err("分支或暂存内容已变化，已保留提交文字，请刷新并核对文件差异。".into());
        }
        Ok(())
    }

    pub fn review_state(&self, path: &str) -> Result<String, String> {
        let head = if self.head == "(initial)" {
            format!("unborn/{}", self.branch)
        } else {
            self.head.clone()
        };
        Ok(format!(
            "{}:{}",
            head,
            git_output(&["-C", path, "write-tree"])?
        ))
    }
}

pub(super) fn commit_paths(path: &str) -> Result<(PathBuf, bool), String> {
    let output = git_output(&[
        "-C",
        path,
        "rev-parse",
        "--git-path",
        "index",
        "--git-path",
        "MERGE_HEAD",
    ])?;
    let (index, merge) = output.split_once('\n').ok_or("未找到 Git 索引位置。")?;
    Ok((
        Path::new(path).join(index.trim_end_matches('\r')),
        Path::new(path).join(merge).exists(),
    ))
}

#[derive(Default)]
pub(super) struct RepositoryConfig {
    pub name: String,
    pub email: String,
    pub remote: String,
}
impl RepositoryConfig {
    pub fn read(path: &str) -> Result<Self, String> {
        let mut command = Command::new("git");
        command.args([
            "-C",
            path,
            "config",
            "--null",
            "--get-regexp",
            r"^(user\.(name|email)|remote\.origin\.url)$",
        ]);
        let output = bounded_command_output(command, GIT_READ_TIMEOUT)?;
        // 没有配置这些项时 --get-regexp 返回 1。
        if !output.status.success()
            && !(output.status.code() == Some(1) && output.stderr.is_empty())
        {
            return Err(sanitized_git_error(
                String::from_utf8_lossy(&output.stderr).trim(),
            ));
        }
        let mut result = Self::default();
        for pair in String::from_utf8_lossy(&output.stdout).split('\0') {
            if let Some((key, value)) = pair.split_once('\n') {
                match key {
                    "user.name" => result.name = value.trim().into(),
                    "user.email" => result.email = value.trim().into(),
                    "remote.origin.url" => result.remote = super::public_remote(value.trim()),
                    _ => {}
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::Snapshot;
    #[test]
    fn snapshot_tracks_only_index_and_branch_and_reads_original_paths() {
        let raw="# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +3 -2\0# stash 1\01 MM N... 100644 100644 100644 abc def 页面 A.ts\02 R. N... 100644 100644 100644 aaa aaa R100 新路径.txt\0旧路径.txt\0? 未跟踪.txt\0";
        let s = Snapshot::parse(raw).unwrap();
        assert_eq!((s.ahead, s.behind, s.has_stash), (3, 2, true));
        assert_eq!(s.files[0].path, "页面 A.ts");
        assert_eq!(s.files[2].index_status, "?");
        assert_eq!(s.renamed["新路径.txt"], "旧路径.txt");
        let readonly = raw
            .replace("1 MM", "1 M.")
            .replace("? 未跟踪.txt", "? 别的文件");
        assert_eq!(s.revision, Snapshot::parse(&readonly).unwrap().revision);
        for change in [
            raw.replace("def", "dff"),
            raw.replace("main", "new"),
            raw.replace("旧路径", "别的路径"),
        ] {
            assert!(Snapshot::parse(&change)
                .unwrap()
                .verify(Some(&s.revision))
                .is_err());
        }
        assert!(Snapshot::parse("# branch.oid abc\0# branch.head main\0u UU N... 100644 100644 100644 100644 aa bb cc conflict.txt\0").unwrap().verify(None).is_err());
    }
}
