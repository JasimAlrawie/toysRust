//! Answers too slow to wait for while typing: asked on a thread and kept until the launcher is
//! shown again. Without a window to wake (tests, Command Palette) they are asked in place.
use std::{any::Any, cell::{Cell, RefCell}, collections::{HashMap, HashSet}, rc::Rc, sync::mpsc};

type Answer = Box<dyn Any + Send>;

pub struct Later {
    /// Called from the thread when an answer is ready.
    wake: Cell<Option<fn(isize)>>,
    /// While set, nothing new is asked: only what is already known is answered.
    pub hold: Cell<bool>,
    target: Cell<isize>,
    done: RefCell<HashMap<String, Rc<Answer>>>,
    /// The kinds with a thread at work: one each, the newest question is asked when it is done.
    busy: RefCell<HashSet<&'static str>>,
    send: mpsc::Sender<(&'static str, String, Answer)>,
    receive: mpsc::Receiver<(&'static str, String, Answer)>,
}

impl Default for Later {
    fn default() -> Self {
        let (send, receive) = mpsc::channel();
        Self { wake: Cell::new(None), hold: Cell::new(false), target: Cell::new(0), done: Default::default(), busy: Default::default(), send, receive }
    }
}

impl Later {
    /// Whether questions go to threads.
    pub fn threaded(&self) -> bool {
        self.wake.get().is_some()
    }

    /// From now on questions go to threads that call `wake(target)` when done.
    pub fn wake_with(&self, wake: fn(isize), target: isize) {
        self.wake.set(Some(wake));
        self.target.set(target);
    }

    /// The answer to `question`, or None while it is being looked for.
    pub fn ask<T: Clone + Default + Send + 'static>(&self, kind: &'static str, question: &str, job: impl FnOnce() -> T + Send + 'static) -> T {
        let key = format!("{kind}\0{question}");
        let known = |key: &str| self.done.borrow().get(key).and_then(|a| a.downcast_ref::<T>().cloned());
        if let Some(answer) = known(&key) {
            return answer;
        }
        if self.hold.get() {
            return T::default();
        }
        let Some(wake) = self.wake.get() else {
            let answer = job();
            self.done.borrow_mut().insert(key, Rc::new(Box::new(answer.clone())));
            return answer;
        };
        if self.busy.borrow_mut().insert(kind) {
            let (send, target) = (self.send.clone(), self.target.get());
            std::thread::spawn(move || {
                if send.send((kind, key, Box::new(job()))).is_ok() {
                    wake(target);
                }
            });
        }
        T::default()
    }

    /// Takes in what the threads found. True if there was something.
    pub fn poll(&self) -> bool {
        let mut any = false;
        for (kind, key, answer) in self.receive.try_iter() {
            self.busy.borrow_mut().remove(kind);
            self.done.borrow_mut().insert(key, Rc::new(answer));
            any = true;
        }
        any
    }

    pub fn forget(&self) {
        self.done.borrow_mut().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_on_a_thread_and_remembers() {
        let later = Later::default();
        assert_eq!(later.ask("n", "a", || 1), 1);
        assert_eq!(later.ask("n", "a", || 2), 1);
        later.hold.set(true);
        assert_eq!((later.ask("n", "a", || 9), later.ask("n", "held", || 9)), (1, 0));
        later.hold.set(false);
        later.forget();
        later.wake_with(|_| {}, 0);
        assert_eq!(later.ask("n", "b", || 3), 0);
        while !later.poll() {
            std::thread::yield_now();
        }
        assert_eq!(later.ask("n", "b", || 4), 3);
    }
}
