//! Controllo dell'impronta dei file installati, prima dell'uso.

use super::catalog::{Catalog, DictationModel};
use super::layout::Layout;
use crate::packages::Verified;
use std::io;

/// Esito del controllo dei file installati.
#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    Valid,
    /// Un file del motore non corrisponde all'impronta fissata nel codice.
    EngineTampered,
    ModelTampered,
}

/// Controlla motore e modello prima di usarli. Bloccante.
pub fn check(
    verified: &Verified,
    layout: &Layout,
    catalog: &Catalog<'_>,
    model: DictationModel,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<Check> {
    for file in catalog.engine_files {
        if !verified.matches(&layout.engine_file(file.name), file.sha256, cancelled)? {
            return Ok(Check::EngineTampered);
        }
    }
    if !verified.matches(&layout.model_file(model), catalog.model(model).sha256, cancelled)? {
        return Ok(Check::ModelTampered);
    }
    Ok(Check::Valid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::testing::FakeCatalog;
    use crate::packages::testing::TempDir;

    #[test]
    fn installed_files_are_checked_again_when_they_change() {
        let dir = TempDir::new("verify-changes");
        let fake = FakeCatalog::new();
        let layout = fake.installed(dir.path());
        let verified = Verified::default();
        let check = || check(&verified, &layout, &fake.catalog(), DictationModel::Base, &|| false).unwrap();
        assert_eq!(check(), Check::Valid);
        assert_eq!(check(), Check::Valid);

        std::fs::write(layout.model_file(DictationModel::Base), b"un modello diverso").unwrap();
        assert_eq!(check(), Check::ModelTampered);

        std::fs::write(layout.engine_file("ggml.dll"), b"una libreria estranea").unwrap();
        assert_eq!(check(), Check::EngineTampered);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let dir = TempDir::new("verify-missing");
        let layout = Layout::new(dir.path());
        let fake = FakeCatalog::new();
        let missing = check(&Verified::default(), &layout, &fake.catalog(), DictationModel::Base, &|| false);
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
