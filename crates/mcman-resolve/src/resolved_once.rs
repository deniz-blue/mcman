use std::{collections::HashMap, future::Future, hash::Hash, sync::Arc};

use tokio::sync::{OnceCell, Semaphore};

use crate::error::ResolveError;

pub type SharedResult<V> = Result<V, Arc<ResolveError>>;

struct Declared<'a, V> {
    users: Vec<&'a str>,
    result: OnceCell<SharedResult<V>>,
}

pub struct ResolvedOnce<'a, K, V>(HashMap<K, Declared<'a, V>>);

impl<K, V> Default for ResolvedOnce<'_, K, V> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<'a, K: Eq + Hash, V: Clone> ResolvedOnce<'a, K, V> {
    pub fn declare(&mut self, key: K, user: &'a str) {
        let declared = self.0.entry(key).or_insert_with(|| Declared {
            users: Vec::new(),
            result: OnceCell::new(),
        });
        if !declared.users.contains(&user) {
            declared.users.push(user);
        }
    }

    pub async fn resolve<'s, F>(
        &'s self,
        key: &K,
        limit: &Semaphore,
        resolve: impl FnOnce(&'s [&'a str]) -> F,
    ) -> SharedResult<V>
    where
        F: Future<Output = Result<V, ResolveError>>,
    {
        let declared = &self.0[key];
        let result = declared.result.get_or_init(|| async {
            let _permit = limit.acquire().await.expect("never closed");

            resolve(&declared.users).await.map_err(Arc::new)
        });

        result.await.clone()
    }

    pub fn count_never_resolved(&self) -> usize {
        self.0
            .values()
            .filter(|declared| !declared.result.initialized())
            .count()
    }
}
