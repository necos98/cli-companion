//! Una skill dell'archivio riletta come l'ha scritta `save`, per portarla su un altro PC.

use super::validate::{check_slug, validate, MAX_BODY_BYTES, MAX_FILES, MAX_FILE_BYTES};
use super::{io_context, parse_description, SkillFile, SkillInput, SKILL_FILE};
use std::fs;
use std::path::Path;

/// Spazio per il frontmatter nel limite di lettura di `SKILL.md`.
const FRONTMATTER_MARGIN: usize = 16 * 1024;

/// La skill `name`, con le stesse regole di `save`: cio' che si legge si puo' risalvare.
pub(crate) fn read(store_root: &Path, name: &str) -> Result<SkillInput, String> {
    check_slug(name)?;
    let dir = store_root.join(name);
    let text = read_text(&dir.join(SKILL_FILE), MAX_BODY_BYTES + FRONTMATTER_MARGIN)?;
    let description = parse_description(&text).ok_or_else(|| format!("Skill '{name}' is not readable."))?;
    let body = text.split_once("\n---\n").map(|(_, body)| body.trim().to_string()).unwrap_or_default();
    let mut files = Vec::new();
    collect(&dir, "", &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let skill = SkillInput { name: name.to_string(), description, body, files };
    validate(&skill)?;
    Ok(skill)
}

/// I file accessori (testo) della cartella; i collegamenti simbolici non si seguono.
fn collect(dir: &Path, prefix: &str, files: &mut Vec<SkillFile>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| io_context(e, "Cannot read the skill folder"))?;
    for entry in entries {
        let entry = entry.map_err(|e| io_context(e, "Cannot read the skill folder"))?;
        let name = entry.file_name().into_string().map_err(|_| "A skill file has an invalid name.".to_string())?;
        let path = format!("{prefix}{name}");
        let kind = entry.file_type().map_err(|e| io_context(e, "Cannot read the skill folder"))?;
        if kind.is_dir() {
            collect(&entry.path(), &format!("{path}/"), files)?;
        } else if kind.is_file() && path != SKILL_FILE {
            if files.len() >= MAX_FILES {
                return Err(format!("A skill can have at most {MAX_FILES} extra files."));
            }
            files.push(SkillFile { content: read_text(&entry.path(), MAX_FILE_BYTES)?, path });
        }
    }
    Ok(())
}

fn read_text(path: &Path, max: usize) -> Result<String, String> {
    let cannot = |e| io_context(e, &format!("Cannot read '{}'", path.display()));
    let size = fs::metadata(path).map_err(cannot)?.len();
    if size > max as u64 {
        return Err(format!("'{}' is larger than {} KB.", path.display(), max / 1024));
    }
    fs::read_to_string(path).map_err(cannot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_skills::save;

    #[test]
    fn a_saved_skill_is_read_back_as_it_was() {
        let store = std::env::temp_dir().join(format!("cc-skill-reading-{}", std::process::id()));
        let _ = fs::remove_dir_all(&store);
        let file = |path: &str| SkillFile { path: path.into(), content: format!("{path}\r\n---\n") };
        let skill = SkillInput {
            name: "note".into(),
            description: "Dice \"ciao\": sempre".into(),
            body: "# Passi\n\n---\n\nFine".into(),
            files: vec![file("run.sh"), file("stile/guida.md")],
        };
        save(&store, &skill).unwrap();
        assert_eq!(read(&store, "note").unwrap(), skill);
        assert!(read(&store, "assente").is_err() && read(&store, "..").is_err());
        let _ = fs::remove_dir_all(&store);
    }
}
