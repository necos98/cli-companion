//! I permessi aggiuntivi che Codex chiede (`RequestPermissionProfile`), in parole: una riga per
//! ogni cosa concessa. Cio' che non si sa dire per intero non si puo' concedere dalla chat,
//! quindi qui nulla si ignora: un campo o un tipo sconosciuto rende illeggibile tutta la richiesta.

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Profile {
    network: Option<Network>,
    file_system: Option<FileSystem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Network {
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct FileSystem {
    entries: Option<Vec<Entry>>,
    read: Option<Vec<String>>,
    write: Option<Vec<String>>,
    glob_scan_max_depth: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    access: Access,
    path: Place,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Access {
    Read,
    Write,
    Deny,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Place {
    Path { path: String },
    GlobPattern { pattern: String },
    Special { value: Special },
}

/// Un posto senza un percorso fisso. `unknown` e cio' che non e' qui non si sa spiegare.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Special {
    Root {},
    Minimal {},
    ProjectRoots { subpath: Option<String> },
    Tmpdir {},
    SlashTmp {},
}

impl Access {
    fn label(self) -> &'static str {
        match self {
            Self::Read => "Lettura",
            Self::Write => "Scrittura",
            Self::Deny => "Nessun accesso",
        }
    }
}

impl Place {
    fn describe(self) -> String {
        match self {
            Self::Path { path } => path,
            Self::GlobPattern { pattern } => format!("i file che corrispondono a {pattern}"),
            Self::Special { value } => match value {
                Special::Root {} => "tutto il disco".to_string(),
                Special::Minimal {} => "i file di sistema indispensabili".to_string(),
                Special::ProjectRoots { subpath: None } => "le cartelle del progetto".to_string(),
                Special::ProjectRoots { subpath: Some(subpath) } => format!("{subpath} nelle cartelle del progetto"),
                Special::Tmpdir {} => "la cartella temporanea".to_string(),
                Special::SlashTmp {} => "/tmp".to_string(),
            },
        }
    }
}

/// Le righe che dicono cosa concede `profile`; `None` se non si legge per intero o non chiede nulla.
pub(super) fn describe(profile: &Value) -> Option<Vec<String>> {
    let profile = Profile::deserialize(profile).ok()?;
    let mut lines: Vec<String> = Vec::new();
    match profile.network.and_then(|network| network.enabled) {
        Some(true) => lines.push("Rete: accesso consentito".to_string()),
        Some(false) => lines.push("Rete: nessun accesso".to_string()),
        None => {}
    }
    if let Some(files) = profile.file_system {
        let plain = |access: Access, paths: Option<Vec<String>>| {
            paths.into_iter().flatten().map(move |path| (access, path)).collect::<Vec<_>>()
        };
        let listed = files.entries.into_iter().flatten().map(|entry| (entry.access, entry.path.describe()));
        let places = plain(Access::Read, files.read).into_iter().chain(plain(Access::Write, files.write)).chain(listed);
        for (access, place) in places {
            if place.trim().is_empty() {
                return None;
            }
            // Gli stessi percorsi possono arrivare in tutte e due le forme.
            let line = format!("{}: {place}", access.label());
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        if let Some(depth) = files.glob_scan_max_depth {
            lines.push(format!("Profondità massima della ricerca dei file: {depth}"));
        }
    }
    (!lines.is_empty()).then_some(lines)
}
