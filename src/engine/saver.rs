//! Saves the profile on a thread of its own, in order, so that nobody waits for the disk who
//! doesn't have to know how it went.

use super::World;
use crate::{Result, osc::lock};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};
use v2osc_core::model::Profile;

type Outcome = Result<Option<String>>;
struct Job {
    profile: Arc<Profile>,
    /// Copy what is saved so far under this prefix first.
    copy: Option<&'static str>,
    replies: Vec<SyncSender<Outcome>>,
}
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    busy: bool,
    /// Why nothing may be saved.
    blocked: Option<String>,
}
#[derive(Default)]
pub struct Saver {
    queue: Mutex<Queue>,
    bell: Condvar,
}
/// Says how a save went. Wait only without holding the engine's lock.
pub struct Ticket(Receiver<Outcome>);
impl Ticket {
    /// The name of the copy, when one was asked for and there was something to copy.
    pub fn wait(self) -> Outcome {
        let lost = |_| Err("Couldn't save the settings".into());
        self.0.recv().unwrap_or_else(lost)
    }
}
impl Saver {
    pub fn block(&self, why: String) {
        lock(&self.queue).blocked = Some(why);
    }
    fn push(&self, mut job: Job) {
        let mut queue = lock(&self.queue);
        // The newest profile holds everything the ones before it did, so one that isn't written yet
        // needn't be, unless the next has to copy it first.
        match queue.jobs.back_mut() {
            Some(last) if last.copy.is_none() && job.copy.is_none() => {
                job.replies.append(&mut last.replies);
                *last = job;
            }
            _ => queue.jobs.push_back(job),
        }
        self.bell.notify_all();
    }
    /// Each failure is told once to whoever `run` was given, also when somebody waits for it.
    pub fn save(&self, profile: Arc<Profile>) {
        self.push(Job {
            profile,
            copy: None,
            replies: vec![],
        });
    }
    pub fn ticket(&self, profile: Arc<Profile>, copy: Option<&'static str>) -> Ticket {
        let (reply, ticket) = sync_channel(1);
        self.push(Job {
            profile,
            copy,
            replies: vec![reply],
        });
        Ticket(ticket)
    }
    pub fn run(self: &Arc<Self>, world: Arc<dyn World>, failed: impl Fn(&str) + Send + 'static) {
        let saver = self.clone();
        std::thread::spawn(move || {
            loop {
                let mut queue = lock(&saver.queue);
                queue.busy = false;
                saver.bell.notify_all();
                let job = loop {
                    if let Some(job) = queue.jobs.pop_front() {
                        break job;
                    }
                    queue = saver.bell.wait(queue).unwrap_or_else(|e| e.into_inner());
                };
                queue.busy = true;
                let blocked = queue.blocked.clone();
                drop(queue);
                let result = blocked.map_or_else(|| write(&*world, &job), Err);
                // Before the replies, so that it already shows when a caller gives up.
                if let Err(e) = &result {
                    failed(e);
                }
                for reply in job.replies {
                    let _ = reply.send(result.clone());
                }
            }
        });
    }
    /// Waits until everything is saved, before the program ends.
    pub fn flush(&self) {
        let end = Instant::now() + Duration::from_secs(10);
        let mut queue = lock(&self.queue);
        while queue.busy || !queue.jobs.is_empty() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let wait = self.bell.wait_timeout(queue, left);
            queue = wait.unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}
fn write(world: &dyn World, job: &Job) -> Outcome {
    let bytes = serde_json::to_vec(&*job.profile).map_err(|e| e.to_string())?;
    let copy = match job.copy {
        Some(prefix) => world.backup(prefix)?,
        None => None,
    };
    world.save(&bytes)?;
    Ok(copy)
}
