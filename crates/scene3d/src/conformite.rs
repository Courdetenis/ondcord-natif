#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn chaque_colonne_suit_la_reference() {
    let oracle: serde_json::Value =
        serde_json::from_str(include_str!("../../../reference/mouvement.json")).unwrap();
    let dt = 1.0 / oracle["images_par_seconde"].as_f64().unwrap();
    let debut = oracle["depart_t"].as_f64().unwrap();
    for groupe in ["gestes", "etats"] {
        for (nom, images) in oracle[groupe].as_object().unwrap() {
            let mut moteur = Mouvement::default();
            let voix = if nom == "parle" { 0.75 } else { 0.0 };
            for (i, image) in images.as_array().unwrap().iter().enumerate() {
                let obtenu = moteur.avance(debut + i as f64 * dt, dt, 0.0, voix, nom);
                for (j, valeur) in obtenu.iter().enumerate() {
                    let attendu = image[j].as_f64().unwrap();
                    assert!(
                        (f64::from(*valeur) - attendu).abs() < 0.02,
                        "{nom} image {i}, {} : {valeur} au lieu de {attendu}",
                        oracle["colonnes"][j]
                    );
                }
            }
        }
    }
}
