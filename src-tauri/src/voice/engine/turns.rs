//! Quando comincia e quando finisce cio' che dice l'utente, un blocco di audio alla volta
//! (puro). Chi ascolta dice solo se nel blocco c'e' una voce.
//!
//! - Si tiene sempre l'audio appena passato: la voce si riconosce dopo la prima sillaba.
//! - Dopo una pausa breve si trascrive in anticipo; se l'utente riprende si butta via.
//! - Il turno si chiude dopo il silenzio scelto dall'utente. Tenendo premuto per parlare il
//!   silenzio non chiude nulla: lo chiude chi rilascia.

use std::collections::VecDeque;

pub const SAMPLE_RATE: usize = 16_000;
/// Campioni di un blocco: quelli che vuole il riconoscitore della voce.
pub const BLOCK_SAMPLES: usize = 512;
/// Durata di un blocco.
pub const BLOCK_MS: usize = BLOCK_SAMPLES * 1000 / SAMPLE_RATE;

/// Audio tenuto da prima che la voce si riconosca (tre blocchi li usa il riconoscitore).
const PRE_ROLL_MS: usize = 480;
/// Silenzio dopo cui si comincia a trascrivere.
const EARLY_MS: usize = 200;
/// Voce riconosciuta, oltre ai blocchi usati per riconoscerla, sotto cui e' un rumore.
const NOISE_MAX_MS: usize = 64;
/// Voce dopo cui e' sicuro che l'utente sta parlando, e non un colpo di tosse.
const SPEAKING_MS: usize = 256;
/// Un turno piu' lungo si chiude da solo: la trascrizione resta breve e la memoria limitata.
const TURN_MAX_MS: usize = 60_000;

const fn blocks(ms: usize) -> usize {
    ms.div_ceil(BLOCK_MS)
}

/// Come si chiude un turno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// Dopo tanti millisecondi di silenzio.
    AfterSilence(usize),
    /// Quando l'utente rilascia il tasto.
    OnRelease,
}

/// Cosa e' successo.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Una voce, forse.
    Heard,
    /// E' davvero una voce.
    Speaking,
    /// Era un rumore, o rilasciando il tasto non c'era nulla.
    Dropped,
    /// Una pausa: conviene trascrivere gia'.
    Paused(Vec<f32>),
    /// L'utente ha ripreso a parlare: la trascrizione anticipata non vale piu'.
    Resumed,
    /// Il turno e' finito, dopo `silence_ms` di silenzio. Senza `audio` vale la trascrizione
    /// anticipata.
    Closed { audio: Option<Vec<f32>>, silence_ms: usize },
}

#[derive(Debug, Default)]
struct Talk {
    audio: Vec<f32>,
    /// Blocchi con la voce.
    voiced: usize,
    /// Blocchi di silenzio consecutivi, fino a ora.
    silent: usize,
    /// Trascrizione anticipata richiesta e ancora valida.
    early: bool,
}

#[derive(Debug)]
pub struct Turns {
    closing: Closing,
    recent: VecDeque<f32>,
    talk: Option<Talk>,
}

impl Turns {
    pub fn new(closing: Closing) -> Self {
        Self { closing, recent: VecDeque::new(), talk: None }
    }

    /// Un blocco di audio; `voice`: contiene una voce.
    pub fn push(&mut self, block: &[f32], voice: bool) -> Vec<Step> {
        let Some(talk) = &mut self.talk else {
            self.recent.extend(block);
            let extra = self.recent.len().saturating_sub(blocks(PRE_ROLL_MS) * BLOCK_SAMPLES);
            self.recent.drain(..extra);
            if !voice {
                return Vec::new();
            }
            let audio = std::mem::take(&mut self.recent).into();
            self.talk = Some(Talk { audio, voiced: 1, ..Talk::default() });
            return vec![Step::Heard];
        };
        talk.audio.extend_from_slice(block);
        if voice {
            talk.voiced += 1;
            talk.silent = 0;
        } else {
            talk.silent += 1;
        }
        let mut steps = Vec::new();
        if voice && talk.early {
            talk.early = false;
            steps.push(Step::Resumed);
        }
        if voice && talk.voiced == blocks(SPEAKING_MS) {
            steps.push(Step::Speaking);
        }
        if talk.audio.len() >= blocks(TURN_MAX_MS) * BLOCK_SAMPLES {
            steps.push(self.close());
            return steps;
        }
        let Closing::AfterSilence(limit) = self.closing else { return steps };
        if talk.silent == blocks(EARLY_MS) && talk.voiced > blocks(NOISE_MAX_MS) {
            talk.early = true;
            steps.push(Step::Paused(talk.audio.clone()));
        }
        if talk.silent >= blocks(limit) {
            steps.push(self.close());
        }
        steps
    }

    /// L'utente ha rilasciato il tasto.
    pub fn release(&mut self) -> Step {
        self.close()
    }

    /// L'audio riparte da un altro momento: quello di prima non si unisce a quello dopo.
    pub fn reset(&mut self) {
        self.recent.clear();
        self.talk = None;
    }

    fn close(&mut self) -> Step {
        self.recent.clear();
        match self.talk.take() {
            Some(talk) if talk.voiced > blocks(NOISE_MAX_MS) => {
                let silence_ms = talk.silent * BLOCK_MS;
                Step::Closed { audio: (!talk.early).then_some(talk.audio), silence_ms }
            }
            _ => Step::Dropped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAUSE: usize = 700;

    /// Fa passare `ms` di audio; ogni campione vale `value`.
    fn play(turns: &mut Turns, ms: usize, voice: bool, value: f32) -> Vec<Step> {
        (0..blocks(ms)).flat_map(|_| turns.push(&[value; BLOCK_SAMPLES], voice)).collect()
    }

    fn talking() -> Turns {
        let mut turns = Turns::new(Closing::AfterSilence(PAUSE));
        play(&mut turns, 1000, false, 0.0);
        assert_eq!(play(&mut turns, 1000, true, 1.0), [Step::Heard, Step::Speaking]);
        turns
    }

    /// I nomi delle cose successe, senza l'audio.
    fn names(steps: &[Step]) -> Vec<&'static str> {
        steps
            .iter()
            .map(|step| match step {
                Step::Heard => "heard",
                Step::Speaking => "speaking",
                Step::Dropped => "dropped",
                Step::Paused(_) => "paused",
                Step::Resumed => "resumed",
                Step::Closed { .. } => "closed",
            })
            .collect()
    }

    #[test]
    fn silence_says_nothing_however_long() {
        let mut turns = Turns::new(Closing::AfterSilence(PAUSE));
        assert!(play(&mut turns, 600_000, false, 0.0).is_empty());
        assert!(turns.recent.len() <= blocks(PRE_ROLL_MS) * BLOCK_SAMPLES);
    }

    #[test]
    fn a_turn_closes_after_the_chosen_silence_with_the_early_transcription() {
        for pause in [500, 700, 1000] {
            let mut turns = Turns::new(Closing::AfterSilence(pause));
            play(&mut turns, 1000, true, 1.0);
            assert_eq!(names(&play(&mut turns, EARLY_MS, false, 0.0)), ["paused"]);
            let rest = blocks(pause) - blocks(EARLY_MS);
            assert!(play(&mut turns, (rest - 1) * BLOCK_MS, false, 0.0).is_empty(), "{pause}");
            let silence_ms = blocks(pause) * BLOCK_MS;
            assert_eq!(play(&mut turns, BLOCK_MS, false, 0.0), [Step::Closed { audio: None, silence_ms }]);
            assert!(play(&mut turns, 5000, false, 0.0).is_empty());
        }
    }

    #[test]
    fn a_short_pause_does_not_split_the_sentence() {
        let mut turns = talking();
        assert_eq!(names(&play(&mut turns, 500, false, 0.0)), ["paused"]);
        assert_eq!(names(&play(&mut turns, 500, true, 2.0)), ["resumed"]);
        // Una pausa ancora piu' breve non si nota nemmeno.
        assert!(play(&mut turns, 100, false, 0.0).is_empty() && play(&mut turns, 200, true, 2.0).is_empty());
        let steps = play(&mut turns, PAUSE, false, 0.0);
        assert_eq!(names(&steps), ["paused", "closed"]);
        let Step::Paused(audio) = &steps[0] else { panic!("trascrizione anticipata") };
        assert!(audio.contains(&1.0) && audio.contains(&2.0), "la frase e' intera");
    }

    #[test]
    fn the_first_syllable_is_kept() {
        let mut turns = Turns::new(Closing::AfterSilence(PAUSE));
        play(&mut turns, 2000, false, 0.0);
        play(&mut turns, 300, false, 0.5);
        play(&mut turns, 500, true, 1.0);
        let steps = play(&mut turns, EARLY_MS, false, 0.0);
        let Step::Paused(audio) = &steps[0] else { panic!("pausa") };
        let kept = audio.iter().filter(|sample| **sample == 0.5).count();
        assert!(kept >= 300 * SAMPLE_RATE / 1000, "{kept}");
    }

    #[test]
    fn a_click_is_dropped_without_transcribing() {
        let mut turns = Turns::new(Closing::AfterSilence(PAUSE));
        let mut steps = play(&mut turns, NOISE_MAX_MS, true, 1.0);
        steps.extend(play(&mut turns, PAUSE, false, 0.0));
        assert_eq!(steps, [Step::Heard, Step::Dropped]);
    }

    #[test]
    fn an_endless_turn_is_closed_and_the_next_one_starts_clean() {
        let mut turns = talking();
        let steps = play(&mut turns, TURN_MAX_MS, true, 1.0);
        assert_eq!(names(&steps)[..2], ["closed", "heard"]);
        assert!(matches!(&steps[0], Step::Closed { audio: Some(audio), silence_ms: 0 }
            if audio.len() <= blocks(TURN_MAX_MS) * BLOCK_SAMPLES));
    }

    #[test]
    fn holding_the_key_silence_never_closes_and_release_does() {
        let mut turns = Turns::new(Closing::OnRelease);
        play(&mut turns, 500, true, 1.0);
        assert!(play(&mut turns, 5000, false, 0.0).is_empty());
        assert!(play(&mut turns, 500, true, 1.0).is_empty());
        assert!(matches!(turns.release(), Step::Closed { audio: Some(_), silence_ms: 0 }));
        assert_eq!(turns.release(), Step::Dropped, "senza voce non c'e' un turno");
    }

    #[test]
    fn a_reset_forgets_what_was_heard() {
        let mut turns = talking();
        turns.reset();
        assert!(play(&mut turns, 5000, false, 0.0).is_empty());
        assert_eq!(turns.release(), Step::Dropped);
    }
}
