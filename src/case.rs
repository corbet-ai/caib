//! The known-answer test set: `b/cases/<id>/case.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// A path to copy into the scratch directory before the run.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSpec {
    pub from: String,
    pub to: String,
}

/// A finding the answer must name: the file (matched by its name) and one of the keywords near it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub file: String,
    pub any: Vec<String>,
    #[serde(default)]
    pub label: String,
}

/// How a case is judged.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Gate {
    Command {
        command: String,
        #[serde(default = "default_gate_timeout")]
        timeout_secs: u64,
    },
    Findings {
        finding: Vec<Finding>,
        min_named: Option<usize>,
    },
    Answers {
        min_right: usize,
        key: BTreeMap<String, String>,
    },
}

fn default_gate_timeout() -> u64 {
    600
}

/// One test case.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub dir: PathBuf,
    pub bucket: String,
    #[serde(default)]
    pub title: String,
    pub private: bool,
    pub prompt: Option<String>,
    pub prompt_file: Option<String>,
    #[serde(default)]
    pub files: Vec<FileSpec>,
    pub gate: Gate,
}

impl Case {
    pub fn parse(id: &str, dir: &Path, text: &str) -> Result<Case> {
        let mut c: Case = toml::from_str(text).with_context(|| format!("case {id}"))?;
        c.id = id.to_owned();
        c.dir = dir.to_owned();
        match (&c.prompt, &c.prompt_file) {
            (Some(_), None) | (None, Some(_)) => {}
            _ => bail!("case {id}: give exactly one of prompt and prompt_file"),
        }
        if let Gate::Answers { min_right, key } = &c.gate
            && *min_right > key.len()
        {
            bail!(
                "case {id}: min_right {min_right} is more than the {} keys",
                key.len()
            );
        }
        if let Gate::Findings { finding, min_named } = &c.gate {
            if finding.is_empty() {
                bail!("case {id}: no findings declared");
            }
            if min_named.is_some_and(|n| n > finding.len()) {
                bail!("case {id}: min_named is more than the findings");
            }
        }
        Ok(c)
    }

    pub fn prompt_text(&self) -> Result<String> {
        match (&self.prompt, &self.prompt_file) {
            (Some(p), _) => Ok(p.clone()),
            (None, Some(f)) => std::fs::read_to_string(self.dir.join(f))
                .with_context(|| format!("case {}: cannot read {f}", self.id)),
            (None, None) => bail!("case {}: no prompt", self.id),
        }
    }
}

/// Load one case from `<root>/<id>/case.toml`.
pub fn load(root: &Path, id: &str) -> Result<Case> {
    let dir = root.join(id);
    let text = std::fs::read_to_string(dir.join("case.toml"))
        .with_context(|| format!("no case {id} under {}", root.display()))?;
    Case::parse(id, &dir, &text)
}

/// Load every case under `root`, sorted by id.
pub fn load_all(root: &Path) -> Result<Vec<Case>> {
    let mut ids = Vec::new();
    for entry in
        std::fs::read_dir(root).with_context(|| format!("cannot read {}", root.display()))?
    {
        let entry = entry?;
        if entry.path().join("case.toml").is_file()
            && let Some(name) = entry.file_name().to_str()
        {
            ids.push(name.to_owned());
        }
    }
    ids.sort();
    ids.iter().map(|id| load(root, id)).collect()
}

/// Replace `${NAME}` by the value of the environment variable NAME.
pub fn expand_env(text: &str) -> Result<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find('}') else {
            bail!("unclosed ${{ in {text:?}");
        };
        let name = &after[..j];
        let value = std::env::var(name)
            .with_context(|| format!("environment variable {name} is not set"))?;
        out.push_str(&value);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_seed_case_loads() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("cases");
        let all = load_all(&root).unwrap();
        assert!(all.len() >= 2);
        for c in &all {
            c.prompt_text().unwrap();
        }
    }
}
