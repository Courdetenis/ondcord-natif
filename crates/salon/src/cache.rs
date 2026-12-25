//! Cache borné : le moins récemment servi sort en premier.

pub(crate) struct Cache<K, V> {
    /// Du plus ancien au plus récent.
    entrees: Vec<(K, V)>,
    capacite: usize,
}

impl<K: PartialEq, V> Cache<K, V> {
    pub fn new(capacite: usize) -> Self {
        Self { entrees: Vec::with_capacity(capacite), capacite }
    }

    pub fn lire(&self, cle: &K) -> Option<&V> {
        self.entrees.iter().find(|(k, _)| k == cle).map(|(_, v)| v)
    }

    /// Marque l'entrée comme servie, pour qu'elle sorte en dernier.
    pub fn servir(&mut self, cle: &K) -> Option<&V> {
        let i = self.entrees.iter().position(|(k, _)| k == cle)?;
        let entree = self.entrees.remove(i);
        self.entrees.push(entree);
        self.entrees.last().map(|(_, v)| v)
    }

    pub fn ranger(&mut self, cle: K, valeur: V) {
        self.entrees.retain(|(k, _)| *k != cle);
        if self.entrees.len() >= self.capacite {
            self.entrees.remove(0);
        }
        self.entrees.push((cle, valeur));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_le_moins_recemment_servi() {
        let mut c = Cache::new(2);
        c.ranger(1, "a");
        c.ranger(2, "b");
        assert_eq!(c.servir(&1), Some(&"a"));
        c.ranger(3, "c");
        assert!(c.lire(&1).is_some() && c.lire(&3).is_some() && c.lire(&2).is_none());
    }
}
