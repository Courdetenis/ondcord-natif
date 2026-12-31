//! Images gardées, du plus récemment au moins récemment servi, sous un plafond d'octets.
use std::{collections::HashMap, hash::Hash};

struct Case<V> {
    vu: u64,
    octets: usize,
    /// `None` : en préparation, ou impossible sans carte graphique.
    valeur: Option<V>,
}

pub struct Memoire<K, V> {
    cases: HashMap<K, Case<V>>,
    plafond: usize,
    octets: usize,
    tour: u64,
}

impl<K: Copy + Eq + Hash, V: Clone> Memoire<K, V> {
    pub fn new(plafond: usize) -> Self {
        Self { cases: HashMap::new(), plafond, octets: 0, tour: 0 }
    }
    /// `None` : jamais demandée. La demande la rend récente.
    pub fn cherche(&mut self, cle: &K) -> Option<Option<V>> {
        self.tour += 1;
        let case = self.cases.get_mut(cle)?;
        case.vu = self.tour;
        Some(case.valeur.clone())
    }
    /// Retient qu'une image est en préparation.
    pub fn reserve(&mut self, cle: K) {
        self.tour += 1;
        self.cases.insert(cle, Case { vu: self.tour, octets: 0, valeur: None });
    }
    /// Range l'image arrivée et rend celles qui ont dû laisser leur place. La dernière arrivée
    /// reste, même plus grosse que le plafond.
    pub fn range(&mut self, cle: K, valeur: Option<V>, octets: usize) -> Vec<V> {
        let Some(case) = self.cases.get_mut(&cle) else { return Vec::new() };
        self.octets = self.octets - case.octets + octets;
        (case.octets, case.valeur) = (octets, valeur);
        let mut jetees = Vec::new();
        while self.octets > self.plafond {
            let vieille = self
                .cases
                .iter()
                .filter(|(c, v)| **c != cle && v.valeur.is_some())
                .min_by_key(|(_, v)| v.vu)
                .map(|(c, _)| *c);
            let Some(case) = vieille.and_then(|c| self.cases.remove(&c)) else { break };
            self.octets -= case.octets;
            jetees.extend(case.valeur);
        }
        jetees
    }
}

#[cfg(test)]
mod tests {
    use super::Memoire;

    #[test]
    fn le_plafond_chasse_les_plus_anciennes() {
        let mut m = Memoire::new(100);
        for c in 1..=3 {
            assert_eq!(m.cherche(&c), None);
            m.reserve(c);
            assert_eq!(m.cherche(&c), Some(None), "en préparation");
        }
        assert!(m.range(1, Some('a'), 40).is_empty());
        assert!(m.range(2, Some('b'), 40).is_empty());
        m.cherche(&1);
        assert_eq!(m.range(3, Some('c'), 40), ['b'], "la moins récemment servie");
        assert_eq!(m.cherche(&2), None);
        assert_eq!(m.cherche(&1), Some(Some('a')));
        m.reserve(4);
        assert_eq!(m.range(4, Some('d'), 500), ['c', 'a'], "l'arrivée reste");
        assert_eq!(m.cherche(&4), Some(Some('d')));
    }
}
