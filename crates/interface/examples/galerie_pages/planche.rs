//! Image 44, la planche des états, avec les seuls composants communs. Le survol et le focus ne se
//! forcent pas : ils se voient à la souris et à la tabulation.

use super::*;

impl Galerie {
    pub(super) fn planche_etats(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let section = |titre: &'static str| {
            div().flex().flex_col().gap(e(2.)).child(div().titre(jetons::TITRE_18).child(titre))
        };
        let rang = |nom: &'static str| {
            div().flex().items_center().gap(e(3.)).h(e(13.5)).child(
                div()
                    .w(e(23.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .child(nom),
            )
        };
        let trio = |suffixe: u64, inactif: bool| {
            [
                Bouton::new(("partager", suffixe), "Partager").principal().desactive(inactif),
                Bouton::new(("annuler", suffixe), "Annuler").desactive(inactif),
            ]
        };
        let colonne = || div().flex().flex_col().flex_none().w(e(100.)).gap(e(6.));

        let gauche = colonne()
            .child(
                section("Boutons")
                    .child(
                        rang("Repos")
                            .children(trio(0, false))
                            .child(Bouton::new("supprimer", "Supprimer").danger()),
                    )
                    .child(
                        rang("Attente")
                            .child(Bouton::new("attente", "Connexion").principal().attente(true)),
                    )
                    .child(rang("Inactif").children(trio(1, true))),
            )
            .child(
                section("Champs")
                    .child(Champ::new(&self.champs[0]))
                    .child(
                        Champ::new(&self.champs[2])
                            .erreur(Some("Déjà pris. Essaie zelie2 ou zelie.k".into())),
                    )
                    .child(Champ::new(&self.champs[1]).valide(true)),
            );

        let cadre = || div().flex().flex_col().p(e(2.)).rounded(jetons::RAYON_IMAGE).bg(c.b1);
        let salon = |nom: &'static str, icone: &'static str| LigneSalon::new(nom, icone, nom);
        let membre = |qui: &'static str| LigneMembreVocal::new(qui, qui, Some(avatar(qui, false)));
        let centre = colonne()
            .child(
                section("Salon dans la liste").child(
                    cadre()
                        .child(salon("Lu", "hash"))
                        .child(salon("Actif", "hash").selectionnee(true))
                        .child(salon("Non lu", "hash").vive(true))
                        .child(salon("Mention", "hash").non_lus(2))
                        .child(salon("Muet", "hash").muette(true))
                        .child(salon("Privé", "lock-simple")),
                ),
            )
            .child(
                section("Voix").child(
                    cadre()
                        .child(membre("Zélie").parle(0.5))
                        .child(membre("Alexis"))
                        .child(membre("Kiwi").etat("microphone-slash"))
                        .child(membre("Marlo").etat("headphones").etat("microphone-slash"))
                        .child(membre("Tim").etat("wifi-medium")),
                ),
            );

        let confirmation = div()
            .flex()
            .flex_col()
            .gap(e(3.))
            .p(e(5.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.b2)
            .shadow(vec![theme::contour(c.filet, px(1.))])
            .child(div().titre(jetons::TITRE_18).child("Supprimer « bons-plans » ?"))
            .child(div().text_color(c.secondaire).child(
                "Ses 214 messages disparaissent pour tout le monde. Impossible de revenir en \
                 arrière.",
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .child(Bouton::new("garder", "Garder").grand().en_fenetre())
                    .child(Bouton::new("jeter", "Supprimer").grand().danger()),
            );
        let choix = div()
            .flex()
            .items_center()
            .gap(e(4.))
            .child(self.interrupteur(0, "Activé", cx))
            .child(self.interrupteur(1, "Désactivé", cx))
            .child(Case::new("cochee", "Cochée", true))
            .child(Case::new("vide", "Décochée", false))
            .child(Curseur::new(&self.curseur, "Volume"));
        let etiquettes = div()
            .flex()
            .items_center()
            .gap(e(2.))
            .child(EtiquetteNom::new("Alexis"))
            .child(EtiquetteNom::new("Zélie").parle(true))
            .child(Segmente::new("salon-grille", ["Salon", "Grille"], self.segment));
        let droite = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(e(6.))
            .child(section("Confirmation").child(confirmation))
            .child(section("Choix").child(choix).child(etiquettes));

        div()
            .flex()
            .size_full()
            .gap(e(11.))
            .px(e(10.))
            .py(e(9.))
            .bg(c.b2)
            .child(gauche)
            .child(centre)
            .child(droite)
            .into_any_element()
    }
}
