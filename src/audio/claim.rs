//! Only one program should take voice commands, or a toggle flips twice. This holds the claim of
//! docs/voice-owner.md while continuous listening is on, and watches for programs that ignore it.

use super::{calm, lock};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

/// Takes, keeps or gives up the claim, and names the program that should have it instead.
type Ask = dyn Fn(bool, bool) -> Option<String> + Send;
/// Gets the ticket of the start that ends, the program's name, and whether listening had started.
type OnRival = dyn Fn(u64, &str, bool) + Send;

enum Message {
    Take(u64, Sender<bool>),
    Release,
}
#[derive(Default)]
struct Shared {
    /// The start that wants the claim or has it.
    holder: Mutex<Option<u64>>,
    anyway: AtomicBool,
}
pub struct Claim {
    shared: Arc<Shared>,
    queue: Sender<Message>,
}
impl Claim {
    /// One thread asks, one call at a time and in order: a release sent after a claim must also
    /// arrive after it. The thread ends when this is dropped.
    pub fn new(ask: Box<Ask>, on_rival: Box<OnRival>, every: Duration) -> Self {
        let shared = Arc::<Shared>::default();
        let (queue, messages) = channel();
        let worker = Worker {
            shared: shared.clone(),
            ask,
            on_rival,
        };
        std::thread::spawn(move || worker.run(messages, every));
        Self { shared, queue }
    }
    /// The answer is whether listening may start. It is false too when the claim was released
    /// while waiting.
    pub fn take(&self, ticket: u64) -> Receiver<bool> {
        let (reply, answer) = channel();
        *lock(&self.shared.holder) = Some(ticket);
        let _ = self.queue.send(Message::Take(ticket, reply));
        answer
    }
    pub fn release(&self) {
        if lock(&self.shared.holder).take().is_some() {
            let _ = self.queue.send(Message::Release);
        }
    }
    /// For this session only: never kept in the settings.
    pub fn insist(&self) {
        self.shared.anyway.store(true, Ordering::Relaxed);
    }
}

struct Worker {
    shared: Arc<Shared>,
    ask: Box<Ask>,
    on_rival: Box<OnRival>,
}
impl Worker {
    fn run(self, messages: Receiver<Message>, every: Duration) {
        let mut watch: Option<(u64, Instant)> = None;
        loop {
            let message = match watch {
                Some((_, due)) => {
                    messages.recv_timeout(due.saturating_duration_since(Instant::now()))
                }
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let (ticket, started, reply) = match (message, watch) {
                (Ok(Message::Take(ticket, reply)), _) => (ticket, false, Some(reply)),
                (Err(RecvTimeoutError::Timeout), Some((ticket, _))) => (ticket, true, None),
                (Ok(Message::Release), _) => {
                    self.ask(false);
                    watch = None;
                    continue;
                }
                (Err(_), _) => return,
            };
            let ours = self.check(ticket, started);
            // Counted from the answer, so a slow check is waited for.
            watch = ours.then(|| (ticket, Instant::now() + every));
            if let Some(reply) = reply {
                let _ = reply.send(ours);
            }
        }
    }
    /// A check that breaks counts as no rival, so it never takes the voice commands away.
    fn ask(&self, listening: bool) -> Option<String> {
        let anyway = self.shared.anyway.load(Ordering::Relaxed);
        calm(|| (self.ask)(listening, anyway)).flatten()
    }
    fn check(&self, ticket: u64, started: bool) -> bool {
        let rival = self.ask(true);
        let mut holder = lock(&self.shared.holder);
        if *holder != Some(ticket) {
            return false;
        }
        let Some(rival) = rival else { return true };
        // The claim was given up with this answer.
        *holder = None;
        drop(holder);
        calm(|| (self.on_rival)(ticket, &rival, started));
        false
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::audio::tests::eventually;
    pub const AGENT: &str = "VRCXD's PC agent";

    /// Stands in for `rivals::rivals`: it holds the claim, or gives it up with a rival's name.
    #[derive(Default)]
    pub struct Backend {
        pub held: AtomicBool,
        pub rival: Mutex<Option<String>>,
        pub calls: Mutex<Vec<(bool, bool)>>,
        /// While this is locked, no call gets an answer.
        pub gate: Mutex<()>,
    }
    impl Backend {
        pub fn ask(&self, listening: bool, anyway: bool) -> Option<String> {
            lock(&self.calls).push((listening, anyway));
            drop(lock(&self.gate));
            let rival = lock(&self.rival).clone().filter(|_| listening && !anyway);
            self.held
                .store(listening && rival.is_none(), Ordering::SeqCst);
            rival
        }
        pub fn held(&self) -> bool {
            self.held.load(Ordering::SeqCst)
        }
        pub fn calls(&self) -> usize {
            lock(&self.calls).len()
        }
    }
    type Seen = Arc<Mutex<Vec<(u64, String, bool)>>>;
    fn setup(every: u64) -> (Arc<Backend>, Seen, Claim) {
        let (backend, seen) = (Arc::<Backend>::default(), Seen::default());
        let (b, s) = (backend.clone(), seen.clone());
        let claim = Claim::new(
            Box::new(move |listening, anyway| b.ask(listening, anyway)),
            Box::new(move |ticket, name, started| lock(&s).push((ticket, name.into(), started))),
            Duration::from_millis(every),
        );
        (backend, seen, claim)
    }
    const NEVER: u64 = 1_000_000;

    #[test]
    fn a_claim_is_taken_kept_and_released() {
        let (b, seen, claim) = setup(NEVER);
        assert!(claim.take(1).recv().unwrap());
        assert!(b.held());
        claim.release();
        claim.release();
        eventually(|| !b.held());
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(b.calls(), 2, "nothing to release twice");
        assert!(lock(&seen).is_empty());
    }
    #[test]
    fn a_rival_refuses_the_start_and_listening_anyway_is_for_this_session() {
        let (b, seen, claim) = setup(NEVER);
        *lock(&b.rival) = Some(AGENT.into());
        assert!(!claim.take(1).recv().unwrap());
        assert_eq!(*lock(&seen), [(1, AGENT.into(), false)]);
        claim.insist();
        assert!(claim.take(2).recv().unwrap());
        assert!(b.held());
        claim.release();
        eventually(|| !b.held());
    }
    #[test]
    fn a_rival_that_appears_is_reported_once_by_checks_that_never_overlap() {
        let (b, seen, claim) = setup(30);
        assert!(claim.take(7).recv().unwrap());
        eventually(|| b.calls() >= 3);
        let gate = lock(&b.gate);
        let before = b.calls();
        // The next check, which then waits for its answer.
        eventually(|| b.calls() > before);
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(b.calls(), before + 1, "a slow check is waited for");
        *lock(&b.rival) = Some(AGENT.into());
        drop(gate);
        eventually(|| !lock(&seen).is_empty());
        assert!(!b.held());
        let after = b.calls();
        *lock(&b.rival) = None;
        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(b.calls(), after, "it does not resume by itself");
        assert_eq!(*lock(&seen), [(7, AGENT.into(), true)]);
    }
    #[test]
    fn pausing_during_a_check_leaves_nothing_held_and_reports_nothing() {
        let (b, seen, claim) = setup(30);
        assert!(claim.take(1).recv().unwrap());
        let gate = lock(&b.gate);
        let before = b.calls();
        *lock(&b.rival) = Some(AGENT.into());
        eventually(|| b.calls() > before);
        claim.release();
        drop(gate);
        eventually(|| lock(&b.calls).last() == Some(&(false, false)));
        eventually(|| !b.held());
        assert!(lock(&seen).is_empty());
    }
}
