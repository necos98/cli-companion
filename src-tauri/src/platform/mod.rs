//! Dove gira un comando (Windows o una distro WSL) e come si lancia.
//!
//! Tutta la conoscenza di piattaforma sta qui: il tipo `Target` (e la sua
//! famiglia `TargetKind`, persistita nei workspace), i costruttori dei
//! comandi (shim npm via `cmd /c`, login script WSL, finestra nascosta),
//! l'esecuzione con timeout e output limitato, le conversioni di path
//! Windows/WSL. Gli altri moduli usano questi tipi invece di confrontare
//! stringhe o costruire `wsl.exe` a mano.

mod command;
mod exec;
mod lifetime;
mod lines;
mod paths;
mod process_tree;
mod screen_lock;
mod target;

pub(crate) use command::{hide_window, wsl_exe, wsl_run_command, WSL_EXE};
pub(crate) use exec::{output_cancellable, output_with_input, output_with_timeout};
pub(crate) use lifetime::spawn_tied_to_app;
pub(crate) use lines::{read_line, Line};
pub(crate) use paths::is_valid_distro_name;
pub use paths::{
    folder_key, forward_slashes, is_inside_folder, is_windows_drive_path, is_windows_style_path, separator_of,
    windows_to_wsl_path, wsl_to_windows_path,
};
pub(crate) use process_tree::{drain_stderr, kill_tree, own_process_group};
pub(crate) use screen_lock::screen_locked;
pub use target::{Target, TargetKind, WINDOWS_KEY};

mod login_path;
#[cfg(target_os = "linux")]
pub(crate) use login_path::import_login_path;
