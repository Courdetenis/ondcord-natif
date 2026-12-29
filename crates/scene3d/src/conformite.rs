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

#[test]
#[ignore = "Nécessite un adaptateur graphique wgpu"]
fn rendu_bgra() -> Result<(), String> {
    let mut rendu = Rendu::new()?;
    for campement in [false, true] {
        let vide = rendu.image(0., &[], true, campement)?;
        assert_eq!(vide.len(), 1280 * 600 * 4);
        assert!(vide.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_ne!(vide, rendu.image(0., &[], false, campement)?);
        let rouge = rendu.image(1., &[(0, 0., 0xff0000)], true, campement)?;
        let p = (310 * 1280 + 640) * 4;
        assert!(rouge[p + 2] > rouge[p]);
        let plein: Vec<_> = (0..10).map(|i| (5 * i + 1, 0.75, 0x4466ff)).collect();
        let image = rendu.image(2., &plein, true, campement)?;
        assert_ne!(vide, image);
    }
    Ok(())
}

#[test]
fn places_dans_la_scene() {
    for n in 1..=10 {
        for i in 0..n {
            let (x, y) = position(i, n);
            assert!((0.0..1280.).contains(&x) && (0.0..600.).contains(&y));
            if i > 0 {
                assert!(x > position(i - 1, n).0);
            }
        }
    }
}
