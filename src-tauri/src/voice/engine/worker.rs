//! Il lavoro di chi ascolta. Un thread legge l'audio e riconosce i turni: non aspetta mai
//! nulla. L'altro trascrive, una frase alla volta, e salta quelle superate.

use super::protocol::{Message, VoiceEvent};
use super::turns::{Closing, Step, Turns, BLOCK_SAMPLES};
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

/// Quanto vale un campione a 16 bit a fondo scala.
const FULL_SCALE: f32 = 32_768.0;

/// Riconosce se c'e' una voce.
pub trait Detector {
    /// `block`: `BLOCK_SAMPLES` campioni.
    fn has_voice(&mut self, block: &[f32]) -> bool;
    fn reset(&mut self);
}

pub trait Transcriber: Send {
    fn transcribe(&mut self, audio: &[f32]) -> String;
}

enum Job {
    /// Trascrive la frase, se nel frattempo non e' stata superata.
    Transcribe { superseded: Arc<AtomicBool>, audio: Vec<f32> },
    /// La frase e' finita: dice l'ultima trascrizione.
    Publish,
}

struct Output<W>(Mutex<W>);

impl<W: Write> Output<W> {
    fn say(&self, event: &VoiceEvent) -> io::Result<()> {
        let mut line = serde_json::to_string(event).map_err(io::Error::other)?;
        line.push('\n');
        let mut out = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        out.write_all(line.as_bytes())?;
        out.flush()
    }
}

/// Ascolta finche' `input` non finisce.
pub fn run(
    closing: Closing,
    detector: impl Detector,
    mut transcriber: impl Transcriber,
    input: impl Read,
    output: impl Write + Send,
) -> io::Result<()> {
    let output = Output(Mutex::new(output));
    output.say(&VoiceEvent::Ready)?;
    std::thread::scope(|scope| {
        let (jobs, queue) = channel();
        let output = &output;
        scope.spawn(move || transcribe_all(&mut transcriber, &queue, output));
        // `jobs` finisce con l'ascolto, e con lui il thread che trascrive.
        let mut ear = Ear { turns: Turns::new(closing), detector, jobs, early: None, output, pending: Vec::new() };
        ear.listen(input)
    })
}

fn transcribe_all(transcriber: &mut impl Transcriber, queue: &Receiver<Job>, output: &Output<impl Write>) {
    let mut last = String::new();
    while let Ok(job) = queue.recv() {
        match job {
            Job::Transcribe { superseded, audio } => {
                if !superseded.load(Ordering::SeqCst) {
                    last = transcriber.transcribe(&audio);
                }
            }
            Job::Publish => {
                let text = std::mem::take(&mut last);
                if output.say(&VoiceEvent::Text { text }).is_err() {
                    // L'app non c'e' piu': fra poco finisce anche stdin.
                    break;
                }
            }
        }
    }
}

struct Ear<'a, D, W> {
    turns: Turns,
    detector: D,
    jobs: Sender<Job>,
    /// La trascrizione anticipata del turno in corso: si scarta se l'utente riprende a parlare.
    /// Quelle dei turni finiti non si scartano piu', anche se sono ancora in coda.
    early: Option<Arc<AtomicBool>>,
    output: &'a Output<W>,
    /// Campioni che non riempiono ancora un blocco.
    pending: Vec<f32>,
}

impl<D: Detector, W: Write> Ear<'_, D, W> {
    fn listen(&mut self, mut input: impl Read) -> io::Result<()> {
        while let Some(message) = Message::read(&mut input)? {
            match message {
                Message::Audio(bytes) => self.hear(&bytes)?,
                Message::Release => {
                    let step = self.turns.release();
                    self.forget();
                    self.act(step)?;
                }
                Message::Reset => {
                    self.turns.reset();
                    self.supersede();
                    self.forget();
                    self.output.say(&VoiceEvent::Reset)?;
                }
            }
        }
        Ok(())
    }

    /// L'audio che arriva dopo non continua quello di prima.
    fn forget(&mut self) {
        self.pending.clear();
        self.detector.reset();
    }

    fn hear(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pending.extend(bytes.as_chunks().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / FULL_SCALE));
        let ready = self.pending.len() / BLOCK_SAMPLES * BLOCK_SAMPLES;
        let audio: Vec<f32> = self.pending.drain(..ready).collect();
        for block in audio.as_chunks::<BLOCK_SAMPLES>().0 {
            let voice = self.detector.has_voice(block);
            for step in self.turns.push(block, voice) {
                self.act(step)?;
            }
        }
        Ok(())
    }

    fn act(&mut self, step: Step) -> io::Result<()> {
        match step {
            Step::Heard => self.output.say(&VoiceEvent::Heard)?,
            Step::Speaking => self.output.say(&VoiceEvent::Speaking)?,
            Step::Dropped => self.output.say(&VoiceEvent::Dropped)?,
            Step::Paused(audio) => self.early = Some(self.transcribe(audio)),
            Step::Resumed => self.supersede(),
            Step::Closed { audio, silence_ms } => {
                self.output.say(&VoiceEvent::Closed { silence_ms: u32::try_from(silence_ms).unwrap_or(u32::MAX) })?;
                self.early = None;
                if let Some(audio) = audio {
                    self.transcribe(audio);
                }
                self.send(Job::Publish);
            }
        }
        Ok(())
    }

    /// Restituisce il segno con cui scartarla.
    fn transcribe(&self, audio: Vec<f32>) -> Arc<AtomicBool> {
        let superseded = Arc::new(AtomicBool::new(false));
        self.send(Job::Transcribe { superseded: Arc::clone(&superseded), audio });
        superseded
    }

    fn supersede(&mut self) {
        if let Some(early) = self.early.take() {
            early.store(true, Ordering::SeqCst);
        }
    }

    fn send(&self, job: Job) {
        // Chi trascrive smette solo se l'app non legge piu': il processo sta per chiudersi.
        let _ = self.jobs.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::engine::turns::{BLOCK_MS, SAMPLE_RATE};

    /// Sopra zero c'e' una voce.
    struct Loudness;

    impl Detector for Loudness {
        fn has_voice(&mut self, block: &[f32]) -> bool {
            block[0] > 0.0
        }

        fn reset(&mut self) {}
    }

    /// La trascrizione e' l'elenco dei valori sentiti.
    struct Echo;

    impl Transcriber for Echo {
        fn transcribe(&mut self, audio: &[f32]) -> String {
            let mut heard: Vec<String> = audio
                .iter()
                .map(|sample| (sample * FULL_SCALE).round() as i32)
                .filter(|value| *value > 0)
                .map(|value| value.to_string())
                .collect();
            heard.dedup();
            heard.join(" ")
        }
    }

    fn sound(value: i16, ms: usize) -> Message {
        let samples = ms * SAMPLE_RATE / 1000;
        Message::Audio((0..samples).flat_map(|_| value.to_le_bytes()).collect())
    }

    fn hear(closing: Closing, messages: &[Message]) -> Vec<VoiceEvent> {
        let mut input = Vec::new();
        for message in messages {
            message.write(&mut input).unwrap();
        }
        let mut output = Vec::new();
        run(closing, Loudness, Echo, input.as_slice(), &mut output).unwrap();
        String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn texts(events: &[VoiceEvent]) -> Vec<String> {
        let text = |event: &'_ VoiceEvent| match event {
            VoiceEvent::Text { text } => Some(text.clone()),
            _ => None,
        };
        events.iter().filter_map(text).collect()
    }

    const PAUSE: Closing = Closing::AfterSilence(700);

    #[test]
    fn a_sentence_becomes_one_text() {
        let events = hear(PAUSE, &[sound(0, 500), sound(5, 1000), sound(0, 1000)]);
        assert_eq!(events[..3], [VoiceEvent::Ready, VoiceEvent::Heard, VoiceEvent::Speaking]);
        assert!(matches!(events[3], VoiceEvent::Closed { silence_ms: 700..=740 }));
        assert_eq!(events[4..], [VoiceEvent::Text { text: "5".into() }]);
    }

    #[test]
    fn a_pause_does_not_split_and_the_early_text_is_replaced() {
        let events = hear(PAUSE, &[sound(5, 1000), sound(0, 400), sound(6, 1000), sound(0, 1000)]);
        assert_eq!(texts(&events), ["5 6"]);
    }

    #[test]
    fn more_turns_keep_their_order() {
        // Fra un turno e l'altro c'e' piu' silenzio di quanto se ne tiene da prima della voce.
        let turn = |value| [sound(value, 800), sound(0, 1500)];
        let events = hear(PAUSE, &[turn(5), turn(6), turn(7)].concat());
        assert_eq!(texts(&events), ["5", "6", "7"]);
    }

    /// Trascrive solo quando l'ascolto e' finito: la fine di `Listening` chiude il canale.
    struct Slow(Receiver<()>);

    impl Transcriber for Slow {
        fn transcribe(&mut self, audio: &[f32]) -> String {
            let _ = self.0.recv();
            Echo.transcribe(audio)
        }
    }

    struct Listening<'a>(&'a [u8], #[allow(dead_code)] Sender<()>);

    impl Read for Listening<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }

    /// Come `hear`, ma i testi arrivano tutti dopo gli altri eventi.
    fn hear_slowly(input: &[u8]) -> Vec<VoiceEvent> {
        let (listening, over) = channel();
        let mut output = Vec::new();
        run(PAUSE, Loudness, Slow(over), Listening(input, listening), &mut output).unwrap();
        String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    #[test]
    fn a_sentence_said_while_transcribing_does_not_erase_the_previous_one() {
        let mut input = Vec::new();
        for message in [sound(5, 800), sound(0, 1500), sound(6, 500), sound(0, 400), sound(7, 500), sound(0, 1500)] {
            message.write(&mut input).unwrap();
        }
        assert_eq!(texts(&hear_slowly(&input)), ["5", "6 7"]);
    }

    #[test]
    fn noise_and_silence_have_no_text() {
        let events = hear(PAUSE, &[sound(0, 1024), sound(5, BLOCK_MS), sound(0, 1000)]);
        assert_eq!(events, [VoiceEvent::Ready, VoiceEvent::Heard, VoiceEvent::Dropped]);
    }

    #[test]
    fn releasing_the_key_closes_the_turn() {
        let events = hear(Closing::OnRelease, &[sound(5, 600), sound(0, 1500), sound(6, 600), Message::Release]);
        assert_eq!(texts(&events), ["5 6"]);
        let nothing = hear(Closing::OnRelease, &[sound(0, 600), Message::Release]);
        assert_eq!(nothing, [VoiceEvent::Ready, VoiceEvent::Dropped]);
    }

    #[test]
    fn after_a_reset_the_old_audio_is_gone() {
        let events = hear(PAUSE, &[sound(5, 1000), Message::Reset, sound(0, 300), sound(6, 600), sound(0, 900)]);
        assert_eq!(texts(&events), ["6"]);
    }

    #[test]
    fn every_reset_is_answered_and_ends_the_open_turn() {
        let events = hear(PAUSE, &[Message::Reset, sound(5, 1000), Message::Reset, sound(0, 2000)]);
        assert_eq!(
            events,
            [VoiceEvent::Ready, VoiceEvent::Reset, VoiceEvent::Heard, VoiceEvent::Speaking, VoiceEvent::Reset]
        );
    }

    #[test]
    fn a_reset_does_not_lose_the_text_of_a_closed_turn() {
        let mut input = Vec::new();
        for message in [sound(5, 800), sound(0, 1500), Message::Reset, sound(6, 800), sound(0, 1500)] {
            message.write(&mut input).unwrap();
        }
        let events = hear_slowly(&input);
        let at = |event: &VoiceEvent| events.iter().position(|e| e == event).unwrap();
        assert!(at(&VoiceEvent::Reset) < at(&VoiceEvent::Text { text: "5".into() }));
        assert_eq!(texts(&events), ["5", "6"]);
    }

    #[test]
    fn audio_arrives_in_pieces_of_any_size() {
        let Message::Audio(whole) = sound(5, 1000) else { unreachable!() };
        let mut messages: Vec<Message> = whole.chunks(246).map(|piece| Message::Audio(piece.to_vec())).collect();
        messages.push(sound(0, 1000));
        assert_eq!(texts(&hear(PAUSE, &messages)), ["5"]);
    }
}
