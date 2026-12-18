//! Cambiare tutta la configurazione dell'app (`transfer`) senza che lo scheduler la usi a meta'.

use super::*;
use crate::schedule::Schedule;

/// Progetti con task in corso citati in un rifiuto.
const MAX_NAMES: usize = 5;

impl AutomationState {
    /// Esegue `apply` con il registro in mano, quindi senza che parta nulla nel frattempo; si rifiuta se
    /// un task e' in corso. `apply` riceve le fasce orarie attuali e risponde con quelle nuove (`None` =
    /// non e' cambiato niente). Riuscito il cambio, le code con task pronti restano in pausa: i nuovi
    /// comandi e permessi non si usano finche' l'utente non le riavvia. Risponde con i loro workspace.
    ///
    /// `apply` puo' prendere il lock dei workspace, come in `with_board_tasks`.
    pub fn change_configuration<H: Host, T>(
        &self,
        host: &H,
        apply: impl FnOnce(&Schedule) -> Result<(T, Option<Schedule>), String>,
    ) -> Result<(T, Vec<String>), String> {
        let (out, paused) = {
            let mut reg = self.registry();
            let busy: Vec<String> =
                reg.boards.values().filter(|b| b.running_count() > 0).map(|b| b.workspace_id.clone()).collect();
            if !busy.is_empty() {
                return Err(running_refusal(host, &busy));
            }
            let (out, schedule) = apply(&reg.auto.sched)?;
            let Some(schedule) = schedule else { return Ok((out, Vec::new())) };
            reg.set_schedule(schedule);
            (out, reg.pause_ready_boards(now_millis()))
        };
        self.reconcile(host);
        Ok((out, paused))
    }
}

fn running_refusal<H: Host>(host: &H, busy: &[String]) -> String {
    let mut names: Vec<String> =
        busy.iter().map(|id| host.workspace(id).map_or_else(|| id.clone(), |ws| ws.name)).collect();
    names.sort();
    let more = if names.len() > MAX_NAMES { ", …" } else { "" };
    names.truncate(MAX_NAMES);
    format!(
        "Ci sono task in corso ({}{more}): cambierebbero regole e permessi mentre lavorano. Aspetta che finiscano o fermali, poi riprova.",
        names.join(", ")
    )
}

impl Registry {
    fn pause_ready_boards(&mut self, now: i64) -> Vec<String> {
        let mut paused = Vec::new();
        for board in self.boards.values_mut() {
            if !board.paused && board.tasks.iter().any(|t| t.status() == TaskStatus::Queued) {
                board.paused = true;
                board.updated_at = now;
                paused.push(board.workspace_id.clone());
            }
        }
        paused.iter().for_each(|id| self.mark_dirty(id));
        paused
    }
}
