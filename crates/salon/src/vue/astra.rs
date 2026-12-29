use super::{Etiquette, VueSalon, dessiner_etiquette};
use gpui_kit::*;
use image::{Frame, RgbaImage};
use protocole::{CouleurCorps, Decor};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Astra {
    moteur: Option<scene3d::Rendu>,
    image: Option<Arc<RenderImage>>,
    travail: Option<Task<()>>,
    debut: Option<Instant>,
    revision: u64,
    affichee: Option<u64>,
    pub(super) repli: bool,
}

impl Astra {
    pub(super) fn actualiser(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub(super) fn en_cours(&self) -> bool {
        self.travail.is_some()
    }
    pub(super) fn liberer(&mut self, cx: &mut App) {
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}

fn couleur(c: CouleurCorps) -> u32 {
    match c {
        CouleurCorps::Corail => 0xFFA19C,
        CouleurCorps::Ciel => 0x8FD3FF,
        CouleurCorps::Soleil => 0xFFDD7E,
        CouleurCorps::Menthe => 0xA5EBCB,
        CouleurCorps::Bonbon => 0xFFB6D6,
        CouleurCorps::Creme => 0xFFF0D6,
        CouleurCorps::Pomme => 0xCDEB9B,
        CouleurCorps::Lavande => 0xC9B0FF,
    }
}

impl VueSalon {
    // L'ordre réseau peut changer entre deux mesures. La première place reste au centre.
    pub(super) fn places_astra(&self) -> Vec<&super::Present> {
        let mut presents: Vec<_> = self.presents.iter().collect();
        presents.sort_by_key(|p| p.place);
        let mut places: Vec<_> = (0..presents.len()).collect();
        let centre = presents.len() / 2;
        places.sort_by_key(|i| (i.abs_diff(centre), *i < centre));
        let mut plan: Vec<_> = places.into_iter().zip(presents).collect();
        plan.sort_by_key(|(i, _)| *i);
        plan.into_iter().map(|(_, p)| p).collect()
    }

    fn preparer_astra(&mut self, cx: &mut Context<Self>) {
        let revision = self.astra.revision;
        if self.astra.en_cours() || (!self.anime && self.astra.affichee == Some(revision)) {
            return;
        }
        let maintenant = Instant::now();
        let origine = *self.astra.debut.get_or_insert(maintenant);
        let t = maintenant.duration_since(origine).as_secs_f32();
        let nuit = self.nuit;
        let campement = self.decor == Decor::Campement;
        let personnes: Vec<_> = self
            .places_astra()
            .into_iter()
            .map(|p| {
                let b = p.personne.bonhomme;
                let voix = if p.personne.micro_coupe || !b.bouche_animee { 0. } else { p.niveau };
                (p.personne.id.0, voix, couleur(b.corps))
            })
            .collect();
        let moteur = self.astra.moteur.take();
        let travail = cx.background_executor().spawn(async move {
            let mut rendu = match moteur {
                Some(r) => r,
                None => scene3d::Rendu::new()?,
            };
            let bgra = rendu.image(t, &personnes, nuit, campement)?;
            let pixels =
                RgbaImage::from_raw(1280, 600, bgra).ok_or("Dimensions du salon invalides")?;
            Ok::<_, String>((rendu, Arc::new(RenderImage::new(vec![Frame::new(pixels)]))))
        });
        self.astra.travail = Some(cx.spawn(async move |vue, cx| {
            let resultat = travail.await;
            // Une seule lecture GPU en vol. Le prochain rendu dépend de la visibilité de la vue.
            let attente = Duration::from_secs_f64(1. / 30.).saturating_sub(maintenant.elapsed());
            if !attente.is_zero() {
                cx.background_executor().timer(attente).await;
            }
            let _ = vue.update(cx, |vue, cx| {
                vue.astra.travail = None;
                match resultat {
                    Ok((moteur, image)) => {
                        vue.astra.moteur = Some(moteur);
                        vue.astra.liberer(cx);
                        vue.astra.image = Some(image);
                        vue.astra.affichee = Some(revision);
                    }
                    Err(erreur) => {
                        eprintln!("Salon Astra indisponible, affichage de secours : {erreur}");
                        vue.astra.repli = true;
                        vue.astra.liberer(cx);
                        vue.charger(cx);
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn astra(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if window.is_visible() {
            self.preparer_astra(cx);
        }
        let image = self.astra.image.clone();
        let noms: Vec<_> =
            self.places_astra().into_iter().map(|p| (p.personne.clone(), p.voix.parle)).collect();
        let fond = if self.nuit { 0x39203f } else { 0xffe6d9 };
        div()
            .size_full()
            .overflow_hidden()
            .bg(rgb(fond))
            .child(container_query(move |taille, _, _| {
                let largeur = f32::from(taille.width);
                let hauteur = f32::from(taille.height);
                // Recadrer les côtés sur les petits écrans sans couper les places occupées.
                let marge = noms
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        let (x, _) = scene3d::position(i, noms.len());
                        (x - 640.).abs() + 72.
                    })
                    .fold(320., f32::max);
                let echelle = (largeur / 1280.)
                    .max(hauteur / 600.)
                    .min(largeur / (2. * marge))
                    .min(hauteur / 420.);
                let gauche = (largeur - 1280. * echelle) / 2.;
                let haut = (hauteur - 600. * echelle) / 2.;
                let mut scene = div().relative().size_full().overflow_hidden();
                if let Some(image) = &image {
                    scene = scene.child(
                        img(image.clone())
                            .absolute()
                            .left(px(gauche))
                            .top(px(haut))
                            .w(px(1280. * echelle))
                            .h(px(600. * echelle))
                            .object_fit(ObjectFit::Fill),
                    );
                }
                let espacement = if noms.len() == 5 { 145. } else { 114. } * echelle;
                let alterner = noms.len() > 1 && espacement < 102.;
                let limite = if noms.len() < 2 {
                    super::ZONE
                } else {
                    (espacement * if alterner { 2. } else { 1. } - 10.).clamp(64., super::ZONE)
                };
                for (i, (p, parle)) in noms.iter().enumerate() {
                    let (x, y) = scene3d::position(i, noms.len());
                    scene = scene.child(dessiner_etiquette(
                        Etiquette {
                            x: gauche + x * echelle,
                            y: haut + y * echelle - if alterner && i % 2 == 1 { 38. } else { 0. },
                            limite,
                            nom: p.nom.clone(),
                            parle: *parle,
                            micro_coupe: p.micro_coupe,
                            sourdine: p.sourdine,
                            enceinte: p.enceinte,
                        },
                        largeur,
                    ));
                }
                scene
            }))
            .into_any_element()
    }
}
