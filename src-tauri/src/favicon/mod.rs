//! Favicon dei workspace: l'icona del progetto mostrata nella sidebar, nell'intestazione del workspace e nella Home.
//! Si cerca solo dentro il progetto, in un elenco fisso di percorsi, mai in rete.
//!
//! - `candidates`: dove si cerca e con quale priorita' (puro).
//! - `html`: le icone dichiarate da una pagina e la risoluzione sicura del loro `href` (puro).
//! - `image`: riconoscimento del formato dai primi byte e tetto di 256 KB (puro).
//! - `search`: la scelta del primo candidato valido da una `IconSource` (puro).
//! - `local`: i candidati letti con un `FileSystem` dentro la radice (Windows).
//! - `wsl`: i candidati letti con un solo `wsl.exe` (script `sh` costante).
//! - `cache`: la copia in `favicons/<workspace_id>.json` e il DTO `WorkspaceFavicon`.
//! - `state`: ricerche recenti, generazioni della cache e decisione sull'aggiornamento.
//! - `commands`: `workspace_favicon`, `refresh_workspace_favicon` e `invalidate`.
//!
//! Dipende da `files` (confine con il disco, percorsi, radice, script WSL), `workspaces`,
//! `store`, `validate`, `platform` e `ttl_cache`; dal ciclo di vita dei workspace lo
//! chiamano solo `remove_workspace` e `set_workspace_location` (`invalidate`).

mod cache;
mod candidates;
mod commands;
mod html;
mod image;
mod local;
mod search;
mod state;
mod wsl;

pub use commands::*;
pub use state::FaviconState;
