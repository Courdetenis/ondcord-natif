use wgpu::naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

#[test]
fn les_nuanceurs_compilent() {
    for source in
        [super::RENDU, concat!(include_str!("cube.wgsl"), include_str!("environnement.wgsl"))]
    {
        let module =
            wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    }
}

/// Un portrait fini, ou quelqu'un qui part, libère ses textures : celles que la scène partage avec
/// lui doivent revenir.
#[test]
#[ignore = "demande une carte graphique"]
fn la_scene_survit_aux_portraits_et_aux_departs() {
    use crate::{pieces::Piece, portrait::Cadrage, portrait::Dessin, vivante::Scene};
    use protocole::{Decor, Famille, Recette};

    let mut rendu = super::Rendu::new().unwrap();
    let mut rates = Vec::new();
    for decor in Decor::TOUS {
        for famille in Famille::TOUS {
            let recette = Recette::de(*famille);
            let mut s = Scene::new(Piece::from(*decor), true);
            for id in 1..=3 {
                s.entre(id, recette, false);
            }
            let mut image = |s: &mut Scene, rendu: &mut super::Rendu, quand: &str| {
                s.avance(0.7);
                for id in s.jetes() {
                    rendu.oublie(id);
                }
                match rendu.image(&s.vue(), [320, 200]) {
                    Ok(_) => s.allege(),
                    Err(e) => rates.push(format!("{decor:?}, {famille:?}, {quand} : {e}")),
                }
            };
            image(&mut s, &mut rendu, "au début");
            let mut d = Dessin::new(recette);
            d.image(&mut rendu, [1.1, 0., 0.12], Cadrage::Tete, [64, 64], true).unwrap();
            for id in d.modeles() {
                rendu.oublie(id);
            }
            image(&mut s, &mut rendu, "après un portrait");
            s.sort(3);
            image(&mut s, &mut rendu, "après un départ");
            for id in s.modeles() {
                rendu.oublie(id);
            }
        }
    }
    assert!(rates.is_empty(), "{} ratés :\n{}", rates.len(), rates.join("\n"));
}
