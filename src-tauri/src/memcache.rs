//! Cache in memoria delle miniature JPEG già pronte, con un tetto in byte.
//!
//! La griglia è virtualizzata: le celle uscite dallo schermo vengono distrutte e,
//! tornando indietro, le miniature vengono richieste di nuovo. Tenerle in RAM evita
//! di rileggerle dal disco (lento se la libreria è su un disco esterno o di rete).

use std::collections::HashMap;
use std::sync::Mutex;

struct Entry {
    bytes: Vec<u8>,
    /// ultimo accesso, per buttare via le meno usate
    stamp: u64,
}

struct Inner {
    map: HashMap<(i64, String), Entry>,
    used: usize,
    clock: u64,
}

pub struct MemCache {
    inner: Mutex<Inner>,
    budget: usize,
}

impl MemCache {
    pub fn new(budget: usize) -> Self {
        MemCache {
            inner: Mutex::new(Inner {
                map: HashMap::new(),
                used: 0,
                clock: 0,
            }),
            budget,
        }
    }

    pub fn get(&self, id: i64, tag: &str) -> Option<Vec<u8>> {
        let mut g = self.inner.lock().ok()?;
        g.clock += 1;
        let now = g.clock;
        let e = g.map.get_mut(&(id, tag.to_string()))?;
        e.stamp = now;
        Some(e.bytes.clone())
    }

    pub fn put(&self, id: i64, tag: &str, bytes: &[u8]) {
        if bytes.len() > self.budget / 16 {
            return;
        }
        let Ok(mut g) = self.inner.lock() else { return };
        g.clock += 1;
        let stamp = g.clock;
        if let Some(old) = g.map.insert((id, tag.to_string()), Entry { bytes: bytes.to_vec(), stamp }) {
            g.used -= old.bytes.len();
        }
        g.used += bytes.len();
        if g.used > self.budget {
            // butta via le meno recenti fino a scendere al 75% del tetto: così lo
            // smaltimento (che ordina tutto) capita di rado
            let mut by_age: Vec<((i64, String), u64)> =
                g.map.iter().map(|(k, e)| (k.clone(), e.stamp)).collect();
            by_age.sort_unstable_by_key(|(_, s)| *s);
            let target = self.budget / 4 * 3;
            for (k, _) in by_age {
                if g.used <= target {
                    break;
                }
                if let Some(e) = g.map.remove(&k) {
                    g.used -= e.bytes.len();
                }
            }
        }
    }

    pub fn clear(&self) {
        let Ok(mut g) = self.inner.lock() else { return };
        g.map.clear();
        g.used = 0;
    }

    /// Dimentica tutte le dimensioni di un elemento (file cambiato o rimosso).
    pub fn remove_id(&self, id: i64) {
        let Ok(mut g) = self.inner.lock() else { return };
        let keys: Vec<(i64, String)> = g.map.keys().filter(|k| k.0 == id).cloned().collect();
        for k in keys {
            if let Some(e) = g.map.remove(&k) {
                g.used -= e.bytes.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_oldest() {
        let c = MemCache::new(1000);
        c.put(1, "256", &[0; 40]);
        c.put(2, "256", &[0; 40]);
        assert!(c.get(1, "256").is_some()); // 1 ora è più recente di 2
        for i in 3..40 {
            c.put(i, "256", &[0; 40]);
        }
        assert!(c.get(2, "256").is_none());
        c.remove_id(39);
        assert!(c.get(39, "256").is_none());
    }
}
