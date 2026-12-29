//! Compare chaque maille à `reference/geometrie.json` : sommets, triangles, boîte, matière.
use glam::DVec3;
use protocole::Recette;
use serde_json::Value;

use crate::{couleur::C, graphe::*, pieces::Piece, vie::Perso};

pub fn reference() -> Value {
    serde_json::from_str(include_str!("../../../reference/geometrie.json")).unwrap()
}
/// `recette` de la référence, complétée des clés que nous ajoutons.
pub fn recette(v: &Value) -> Recette {
    let mut v = v.clone();
    v["version"] = 1.into();
    if v.get("effet").is_none() {
        v["effet"] = "auto".into();
    }
    serde_json::from_value(v).unwrap()
}
struct Ligne {
    sommets: usize,
    triangles: usize,
    centre: DVec3,
    taille: DVec3,
    genre: &'static str,
    couleur: [f32; 3],
    rugosite: f64,
    vernis: f64,
}
/// Parcours en profondeur, comme `traverse`.
fn lignes(m: &Modele, n: Noeud, sortie: &mut Vec<Ligne>) {
    let x = &m.noeuds[n];
    if !x.visible {
        return;
    }
    if let Objet::Maille { geo, mat } | Objet::Lignes { geo, mat } = &x.objet {
        let (g, a) = (&m.geos[*geo], &m.mats[*mat]);
        let boite = |p: &mut dyn Iterator<Item = DVec3>| {
            p.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)))
        };
        // Comme `Box3.setFromObject` : les huit coins de la boîte locale, pas chaque sommet.
        let l = boite(&mut (0..g.positions.len()).map(|i| g.p(i)));
        let (min, max) = boite(&mut (0..8).map(|i| {
            let c = |bit: usize, a: f64, b: f64| if i >> bit & 1 == 0 { a } else { b };
            let coin = DVec3::new(c(0, l.0.x, l.1.x), c(1, l.0.y, l.1.y), c(2, l.0.z, l.1.z));
            x.monde.transform_point3(coin)
        }));
        let (genre, fois) = match a.genre {
            Genre::Fourrure { couches, .. } => ("Shader", couches),
            Genre::Coque { .. } => ("Shader", 1),
            Genre::Dessin => ("Toon", 1),
            Genre::Basique if matches!(x.objet, Objet::Lignes { .. }) => ("LineBasic", 1),
            Genre::Basique => ("Basic", 1),
            Genre::Physique => ("Physical", 1),
        };
        for _ in 0..fois {
            sortie.push(Ligne {
                sommets: g.positions.len(),
                triangles: g.triangles(),
                centre: (min + max) / 2.,
                taille: max - min,
                genre,
                couleur: a.couleur,
                rugosite: a.rugosite.into(),
                vernis: a.vernis.into(),
            });
        }
    }
    for e in &x.enfants {
        lignes(m, *e, sortie);
    }
}
/// Écarts entre un modèle et les mailles attendues.
pub fn ecarts(m: &Modele, attendu: &Value, tolerance: f64) -> Vec<String> {
    let mut l = Vec::new();
    lignes(m, RACINE, &mut l);
    let a = attendu.as_array().unwrap();
    let mut e = Vec::new();
    if l.len() != a.len() {
        e.push(format!("{} mailles au lieu de {}", l.len(), a.len()));
    }
    for (i, (l, a)) in l.iter().zip(a).enumerate() {
        let v3 = |v: &Value| DVec3::from([0, 1, 2].map(|i| v[i].as_f64().unwrap()));
        let entier = |v: &Value| v.as_u64().unwrap() as usize;
        if l.sommets != entier(&a[0]) || l.triangles != entier(&a[1]) {
            e.push(format!(
                "{i} : {} sommets, {} triangles au lieu de {a}",
                l.sommets, l.triangles
            ));
        }
        if (l.centre - v3(&a[2])).abs().max_element() > tolerance
            || (l.taille - v3(&a[3])).abs().max_element() > tolerance
        {
            e.push(format!("{i} : boîte {:.3} {:.3} au lieu de {a}", l.centre, l.taille));
        }
        let genre = a[4].as_str().unwrap();
        if l.genre != genre && !(l.genre == "Physical" && genre == "Standard") {
            e.push(format!("{i} : {} au lieu de {a}", l.genre));
        }
        if let Some(c) = a[5].as_str() {
            let c = C::lit(c).unwrap().lineaire();
            if (0..3).any(|j| (l.couleur[j] - c[j]).abs() > 0.006) {
                e.push(format!("{i} : couleur {:?} au lieu de {a}", l.couleur));
            }
        }
        for (v, a, nom) in [(l.rugosite, &a[6], "rugosité"), (l.vernis, &a[7], "vernis")] {
            if a.as_f64().is_some_and(|a| (a - v).abs() > 0.001) {
                e.push(format!("{i} : {nom} {v} au lieu de {a}"));
            }
        }
    }
    e
}

fn verifie(nom: &str, v: &Value) -> Option<String> {
    let mut p = Perso::new(recette(&v["recette"]), 1);
    p.m.maj();
    let mut e = ecarts(&p.m, &v["mailles"], 0.012);
    let h = v["hauteur"].as_f64().unwrap();
    if (p.hauteur - h).abs() > 0.002 {
        e.push(format!("hauteur {} au lieu de {h}", p.hauteur));
    }
    let n = e.len();
    e.truncate(4);
    (n > 0).then(|| format!("{nom} : {n} écarts\n    {}", e.join("\n    ")))
}

#[test]
fn chaque_perso_a_les_mailles_de_la_reference() {
    let r = reference();
    let tous: Vec<(String, &Value)> = ["familles", "options", "personnes"]
        .iter()
        .flat_map(|g| r[g].as_object().unwrap().iter().map(move |(n, v)| (format!("{g}/{n}"), v)))
        .collect();
    assert_eq!(tous.len(), 151);
    // Par lots : un seul fil mettrait près d'une minute.
    let mauvais: Vec<String> = std::thread::scope(|s| {
        let fils: Vec<_> = tous
            .chunks(26)
            .map(|lot| {
                s.spawn(move || lot.iter().filter_map(|(n, v)| verifie(n, v)).collect::<Vec<_>>())
            })
            .collect();
        fils.into_iter().flat_map(|f| f.join().unwrap()).collect()
    });
    assert!(mauvais.is_empty(), "{} sur {}\n{}", mauvais.len(), tous.len(), mauvais.join("\n"));
}

#[test]
fn le_salon_a_les_mailles_de_la_reference() {
    let r = reference();
    let mut mauvais = Vec::new();
    for (nom, piece, nuit) in
        [("salon/nuit", Piece::Salon, true), ("salon/jour", Piece::Salon, false)]
    {
        let mut u = piece.batit(nuit).0;
        u.m.maj();
        let a = &r["pieces"][nom];
        let mut e = ecarts(&u.m, &a["mailles"], 0.012);
        for (i, p) in a["places"].as_array().unwrap().iter().enumerate() {
            for (j, v) in piece.places()[i].iter().enumerate() {
                assert_eq!(p[j].as_f64().unwrap(), *v, "{nom}, place {i}");
            }
        }
        let n = e.len();
        e.truncate(12);
        if n > 0 {
            mauvais.push(format!("{nom} : {n} écarts\n    {}", e.join("\n    ")));
        }
    }
    assert!(mauvais.is_empty(), "{}", mauvais.join("\n"));
}
