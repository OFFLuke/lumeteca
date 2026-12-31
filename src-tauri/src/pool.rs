//! Piccolo pool di thread. In modalità LIFO serve per primo l'ultimo lavoro
//! richiesto: quando scorri velocemente la griglia, le miniature appena
//! diventate visibili passano davanti a quelle ormai fuori schermo.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

type Job = Box<dyn FnOnce() + Send + 'static>;

#[derive(Clone)]
pub struct Pool {
    inner: Arc<(Mutex<VecDeque<Job>>, Condvar)>,
    lifo: bool,
}

impl Pool {
    pub fn new(threads: usize, name: &str, lifo: bool) -> Self {
        let inner: Arc<(Mutex<VecDeque<Job>>, Condvar)> = Arc::default();
        for i in 0..threads.max(1) {
            let inner = inner.clone();
            std::thread::Builder::new()
                .name(format!("{name}-{i}"))
                .spawn(move || {
                    crate::thumbs::init_thread();
                    loop {
                        let job = {
                            let (lock, cv) = &*inner;
                            let mut q = lock.lock().unwrap();
                            loop {
                                let next = if lifo { q.pop_back() } else { q.pop_front() };
                                if let Some(j) = next {
                                    break j;
                                }
                                q = cv.wait(q).unwrap();
                            }
                        };
                        // un panic in un lavoro non deve uccidere il thread
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                })
                .expect("impossibile avviare il thread");
        }
        Pool { inner, lifo }
    }

    pub fn spawn(&self, f: impl FnOnce() + Send + 'static) {
        let _ = self.lifo;
        let (lock, cv) = &*self.inner;
        lock.lock().unwrap().push_back(Box::new(f));
        cv.notify_one();
    }
}
