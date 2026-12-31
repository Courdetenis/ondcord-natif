//! Jetons de couleur des cinq ambiances, modes clair, sombre et automatique.

use gpui_kit::{
    App, BoxShadow, Global, Hsla, Pixels, Rgba, Window, WindowAppearance, point, px, rgb, rgba,
};
use protocole::{Ambiance, Couleur};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Clair,
    #[default]
    Sombre,
    /// Suit Windows ou Linux.
    Automatique,
}

/// Jetons résolus pour l'ambiance et le mode en cours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Couleurs {
    pub clair: bool,
    /// Fond de fenêtre.
    pub b0: Hsla,
    /// Panneaux latéraux.
    pub b1: Hsla,
    /// Contenu.
    pub b2: Hsla,
    /// Contrôles.
    pub b3: Hsla,
    /// État actif.
    pub b4: Hsla,
    /// Menus et cartes flottantes.
    pub pop: Hsla,
    pub accent: Hsla,
    pub texte: Hsla,
    pub secondaire: Hsla,
    pub discret: Hsla,
    pub filet: Hsla,
    /// Réservé à la voix et à la mention de soi.
    pub voix: Hsla,
    pub succes: Hsla,
    /// Absence, avertissement.
    pub absent: Hsla,
    /// Anneau de voix : le jaune, foncé en clair pour rester visible.
    pub anneau: Hsla,
    /// Fond d'un message qui mentionne la personne.
    pub fond_mention: Hsla,
    /// Raccrocher, supprimer : le fond d'un bouton ou une icône.
    pub danger: Hsla,
    /// Le même rouge en texte, lisible sur tous les fonds de l'ambiance.
    pub erreur: Hsla,
    pub sur_accent: Hsla,
    pub sur_danger: Hsla,
    /// Bouton de suppression survolé.
    pub danger_survol: Hsla,
    /// Boutons d'interrupteur, curseur, contour des éléments posés sur un décor.
    pub blanc: Hsla,
    /// Fond des étiquettes de nom et de la barre d'appel, identique partout.
    pub bulle: Hsla,
    pub sur_bulle: Hsla,
    /// Texte et icône d'un pad qui joue.
    pub sur_pad: Hsla,
    /// Voile derrière une fenêtre modale.
    pub voile: Hsla,
    /// Ombres portées.
    pub ombre: Hsla,
}

impl Couleurs {
    /// Le mode clair utilise toujours Lait fraise. Lait fraise n'ayant pas de version sombre,
    /// il y prend Réglisse.
    pub fn resoudre(ambiance: Ambiance, clair: bool) -> Self {
        let ambiance = match (clair, ambiance) {
            (true, _) => Ambiance::LaitFraise,
            (false, Ambiance::LaitFraise) => Ambiance::Reglisse,
            (false, autre) => autre,
        };
        // b0, b1, b2, b3, b4, accent, texte, secondaire, discret, filet
        let p: [u32; 9];
        let (filet, pop): (u32, u32);
        (p, filet, pop) = match ambiance {
            Ambiance::Reglisse => (
                [
                    0x140A15, 0x1B0E1C, 0x241225, 0x381E37, 0x502C4D, 0xFF9ECB, 0xFFF1F6, 0xDCC2D1,
                    0xB093A8,
                ],
                0xFFFFFF14,
                0x2E182D,
            ),
            Ambiance::Cassis => (
                [
                    0x2A0F22, 0x370F2F, 0x45143B, 0x621F54, 0x82306F, 0xFF9ECB, 0xFDF4F9, 0xE6CBDC,
                    0xC3A0B7,
                ],
                0xFFDCF01F,
                0x54194A,
            ),
            Ambiance::LaitFraise => (
                [
                    0xFFC4DD, 0xFFE3EF, 0xFFFFFF, 0xFFDCE9, 0xFFBFD8, 0xFF6FAE, 0x331329, 0x643B56,
                    0x744860,
                ],
                0x5A123A1F,
                0xFFFFFF,
            ),
            Ambiance::Caramel => (
                [
                    0x241006, 0x31170A, 0x3F1F0D, 0x5C3015, 0x7B4420, 0xFFB92E, 0xFDF6EE, 0xE6D2BE,
                    0xC2A78E,
                ],
                0xFFECD01F,
                0x4C2711,
            ),
            Ambiance::BleuNuit => (
                [
                    0x07123A, 0x0B1A4A, 0x10225C, 0x1B347F, 0x2A4AA6, 0x55B4FF, 0xF1F5FB, 0xBBC9DF,
                    0x93A6C4,
                ],
                0xD8E8FF1C,
                0x152B70,
            ),
        };
        let c = |i: usize| Hsla::from(rgb(p[i]));
        Self {
            clair,
            b0: c(0),
            b1: c(1),
            b2: c(2),
            b3: c(3),
            b4: c(4),
            pop: rgb(pop).into(),
            accent: c(5),
            texte: c(6),
            secondaire: c(7),
            discret: c(8),
            filet: rgba(filet).into(),
            voix: rgb(0xF0C83F).into(),
            anneau: rgb(if clair { 0xE3A500 } else { 0xF0C83F }).into(),
            fond_mention: melanger(rgb(if clair { 0xE3A500 } else { 0xF0C83F }).into(), c(2), 0.09),
            succes: rgb(if clair { 0x1F8F67 } else { 0x4FE3A5 }).into(),
            absent: rgb(0xFFB92E).into(),
            danger: rgb(0xE0303F).into(),
            // Assombrir le rouge de trois niveaux pour atteindre 4,5 sur le fond rose b0.
            erreur: rgb(if clair { 0xB1232E } else { 0xFF8F95 }).into(),
            sur_accent: rgb(0x2A0F22).into(),
            sur_danger: rgb(0xFFFFFF).into(),
            danger_survol: rgb(0xF0666B).into(),
            blanc: rgb(0xFFFFFF).into(),
            bulle: rgb(0x1D0C1C).into(),
            sur_bulle: rgb(0xFFF1F6).into(),
            sur_pad: rgb(0x2A0F22).into(),
            voile: rgba(0x050307A6).into(),
            ombre: rgba(0x00000066).into(),
        }
    }

    /// `contraste` de 0 à 100. Au-dessus de la maquette, les textes s'éloignent des fonds et les
    /// contrôles ressortent ; au-dessous, seul le texte principal s'adoucit, le reste étant déjà à
    /// la limite de la lecture.
    fn contrastees(self, contraste: f32) -> Self {
        let neutre = LECTURE[1];
        if contraste <= neutre {
            let part = 0.7 * (1. - contraste.max(0.) / neutre);
            if part == 0. {
                return self;
            }
            return Self { texte: melanger(self.secondaire, self.texte, part), ..self };
        }
        let part = (contraste.min(100.) - neutre) / (100. - neutre);
        let noir = rgb(0x000000).into();
        let (bout, fond) = if self.clair { (noir, self.blanc) } else { (self.blanc, noir) };
        let texte = melanger(bout, self.texte, part);
        let creuser = |b| melanger(fond, b, 0.25 * part);
        Self {
            b0: creuser(self.b0),
            b1: creuser(self.b1),
            b2: creuser(self.b2),
            texte,
            secondaire: melanger(texte, self.secondaire, 0.8 * part),
            discret: melanger(texte, self.discret, 0.7 * part),
            filet: self.filet.opacity(1. + 2. * part),
            ..self
        }
    }

    /// Couleur du pseudo, celle du bonhomme. En clair : 40 % de la couleur, le reste en texte.
    /// Contraste de 4,5 sur tous les fonds : en sombre la couleur s'éclaircit, en clair le jaune
    /// et la crème en gardent moins de 40 %.
    pub fn pseudo(&self, corps: Couleur) -> Hsla {
        let couleur = Hsla::from(rgb(corps.rvb()));
        // Marron, nuit et bleu disparaîtraient sur un fond sombre.
        let mut couleur = Hsla { l: couleur.l.max(0.68), ..couleur };
        let fonds = [self.b0, self.b1, self.b2, self.b3, self.pop];
        let lisible = |c: Hsla| fonds.iter().all(|fond| contraste(c, *fond) >= 4.5);
        if self.clair {
            let mut part = 0.40;
            while part > 0. && !lisible(melanger(couleur, self.texte, part)) {
                part -= 0.05;
            }
            return melanger(couleur, self.texte, part.max(0.));
        }
        while couleur.l < 1. && !lisible(couleur) {
            couleur.l += 0.02;
        }
        couleur
    }

    /// Anneau de 4 px séparé de l'élément par 2 px de fond : focus clavier et sélection.
    pub fn halo(&self, fond: Hsla, couleur: Hsla) -> Vec<BoxShadow> {
        // GPUI peint dans l'ordre : le dernier est au-dessus.
        vec![contour(couleur, px(4.)), contour(fond, px(2.))]
    }

    /// Fond des menus (`maquettes/html/style.css`).
    pub fn fond_menu(&self) -> Hsla {
        self.pop
    }

    /// Icône de la ligne choisie sur fond blanc, en mode clair.
    pub fn accent_fort(&self) -> Hsla {
        rgb(0xD63C7E).into()
    }

    /// Anneau de focus clavier posé sur le contenu : blanc en sombre, encre en clair.
    pub fn focus(&self) -> Vec<BoxShadow> {
        self.halo(self.b2, self.texte)
    }
}

/// Tranche intérieure des boutons et pads. Une hauteur positive enfonce la touche.
pub fn tranche(fond: Hsla, hauteur: Pixels) -> BoxShadow {
    let mut relief = contour(melanger(fond, rgb(0x1A0030).into(), 0.72), px(0.)).inset();
    relief.offset.y = hauteur;
    relief
}

/// `filter: brightness(p)` du CSS.
pub fn eclaircir(couleur: Hsla, p: f32) -> Hsla {
    let c = Rgba::from(couleur);
    let f = |v: f32| (v * p).min(1.);
    Rgba { r: f(c.r), g: f(c.g), b: f(c.b), a: c.a }.into()
}

/// Relief d'un bouton plein : tranche sombre en bas, filet de lumière en haut.
pub fn relief(fond: Hsla) -> Vec<BoxShadow> {
    let mut lumiere = contour(Hsla::from(rgb(0xFFFFFF)).opacity(0.3), px(0.)).inset();
    lumiere.offset.y = px(1.);
    vec![tranche(fond, px(-3.)), lumiere]
}

/// Contour plein autour d'un élément, comme `box-shadow: 0 0 0 Npx` en CSS.
pub fn contour(couleur: Hsla, epaisseur: Pixels) -> BoxShadow {
    BoxShadow {
        color: couleur,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: epaisseur,
        inset: false,
    }
}

/// Contour intérieur, comme `box-shadow: inset 0 0 0 Npx` en CSS.
pub fn filet_interieur(couleur: Hsla, epaisseur: Pixels) -> Vec<BoxShadow> {
    vec![contour(couleur, epaisseur).inset()]
}

/// Couleurs des six pads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouleurPad {
    Ciel,
    Soleil,
    Rose,
    Menthe,
    Saumon,
    Lavande,
}

impl CouleurPad {
    pub fn couleur(self) -> Hsla {
        rgb(match self {
            Self::Ciel => 0x55B4FF,
            Self::Soleil => 0xF0C83F,
            Self::Rose => 0xFF82BD,
            Self::Menthe => 0x25C4C1,
            Self::Saumon => 0xFF8F2E,
            Self::Lavande => 0xA57BFF,
        })
        .into()
    }
}

/// `color-mix(in oklab, a p, b)` pour deux couleurs opaques.
pub fn melanger(a: Hsla, b: Hsla, p: f32) -> Hsla {
    let (a, b) = (vers_oklab(a.into()), vers_oklab(b.into()));
    let m: [f32; 3] = std::array::from_fn(|i| a[i] * p + b[i] * (1. - p));
    depuis_oklab(m).into()
}

/// Rapport de contraste des WCAG.
fn contraste(a: Hsla, b: Hsla) -> f32 {
    let luminance = |c: Hsla| {
        let c = Rgba::from(c);
        let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn vers_oklab(c: Rgba) -> [f32; 3] {
    let lineaire = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (lineaire(c.r), lineaire(c.g), lineaire(c.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn depuis_oklab([l_, a, b]: [f32; 3]) -> Rgba {
    let l = (l_ + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (l_ - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (l_ - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let gamma = |v: f32| {
        let v = v.clamp(0., 1.);
        if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
    };
    Rgba {
        r: gamma(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        g: gamma(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        b: gamma(-0.0041960863 * l - 0.703_418_6 * m + 1.707_614_7 * s),
        a: 1.,
    }
}

/// Taille du texte des maquettes, en pixels, et contraste, de 0 à 100.
pub const LECTURE: [f32; 2] = [15., 60.];
/// Tailles proposées.
pub const TAILLES: [f32; 2] = [13., 18.];

/// Le choix de la personne et l'état du système.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    ambiance: Ambiance,
    /// Ambiance du serveur ouvert, qui passe avant celle de la personne.
    serveur: Option<Ambiance>,
    mode: Mode,
    systeme_clair: bool,
    /// Voir [`LECTURE`].
    lecture: [f32; 2],
    couleurs: Couleurs,
}

impl Global for Theme {}

impl Theme {
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn ambiance(&self) -> Ambiance {
        self.ambiance
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }
}

/// Les jetons en cours. [`crate::initialiser`] doit avoir été appelé.
pub fn couleurs(cx: &App) -> Couleurs {
    Theme::global(cx).couleurs
}

pub fn initialiser(cx: &mut App) {
    cx.set_global(Theme {
        ambiance: Ambiance::default(),
        serveur: None,
        mode: Mode::default(),
        systeme_clair: false,
        lecture: LECTURE,
        couleurs: Couleurs::resoudre(Ambiance::default(), false),
    });
}

/// Change d'ambiance ou de mode sans redémarrer. Sans effet si rien ne change.
pub fn choisir(ambiance: Ambiance, mode: Mode, cx: &mut App) {
    appliquer(cx, |theme| {
        theme.ambiance = ambiance;
        theme.mode = mode;
    });
}

/// Comme [`LECTURE`]. Agit tout de suite dans toute la fenêtre.
pub fn choisir_lecture(lecture: [f32; 2], cx: &mut App) {
    appliquer(cx, |theme| theme.lecture = lecture);
}

/// 1 est la taille des maquettes.
pub(crate) fn echelle_du_texte(cx: &App) -> f32 {
    Theme::global(cx).lecture[0].clamp(TAILLES[0], TAILLES[1]) / LECTURE[0]
}

/// Prend l'ambiance du serveur ouvert, ou rend la sienne à la personne.
pub fn pour_serveur(ambiance: Option<Ambiance>, cx: &mut App) {
    appliquer(cx, |theme| theme.serveur = ambiance);
}

fn systeme(apparence: WindowAppearance, cx: &mut App) {
    let clair = matches!(apparence, WindowAppearance::Light | WindowAppearance::VibrantLight);
    appliquer(cx, |theme| theme.systeme_clair = clair);
}

/// Suit l'apparence du système pour le mode automatique.
pub fn suivre_systeme(window: &mut Window, cx: &mut App) {
    systeme(window.appearance(), cx);
    window.observe_window_appearance(|window, cx| systeme(window.appearance(), cx)).detach();
}

fn appliquer(cx: &mut App, changer: impl FnOnce(&mut Theme)) {
    let mut theme = *Theme::global(cx);
    changer(&mut theme);
    let clair = match theme.mode {
        Mode::Clair => true,
        Mode::Sombre => false,
        Mode::Automatique => theme.systeme_clair,
    };
    let couleurs = Couleurs::resoudre(theme.serveur.unwrap_or(theme.ambiance), clair)
        .contrastees(theme.lecture[1]);
    let redessiner = couleurs != theme.couleurs
        || theme.lecture != Theme::global(cx).lecture
        || theme.mode != Theme::global(cx).mode
        || theme.ambiance != Theme::global(cx).ambiance;
    theme.couleurs = couleurs;
    cx.set_global(theme);
    if redessiner {
        cx.refresh_windows();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexa(couleur: Hsla) -> u32 {
        let c = Rgba::from(couleur);
        let o = |v: f32| (v * 255.).round() as u32;
        o(c.r) << 16 | o(c.g) << 8 | o(c.b)
    }

    #[test]
    fn le_clair_prend_toujours_lait_fraise() {
        for ambiance in
            [Ambiance::Reglisse, Ambiance::Cassis, Ambiance::Caramel, Ambiance::BleuNuit]
        {
            assert_eq!(hexa(Couleurs::resoudre(ambiance, true).b0), 0xFFC4DD);
            assert_ne!(hexa(Couleurs::resoudre(ambiance, false).b0), 0xFFC4DD);
        }
        assert_eq!(hexa(Couleurs::resoudre(Ambiance::LaitFraise, false).b0), 0x140A15);
    }

    #[test]
    fn les_textes_se_lisent_dans_les_cinq_ambiances() {
        for (ambiance, clair) in [
            (Ambiance::Reglisse, false),
            (Ambiance::Cassis, false),
            (Ambiance::Caramel, false),
            (Ambiance::BleuNuit, false),
            (Ambiance::LaitFraise, true),
        ] {
            let c = Couleurs::resoudre(ambiance, clair);
            for fond in [c.b0, c.b1, c.b2, c.b3, c.pop] {
                for (nom, texte) in [
                    ("erreur", c.erreur),
                    ("texte", c.texte),
                    ("secondaire", c.secondaire),
                    ("discret", c.discret),
                ] {
                    let lu = contraste(texte, fond);
                    assert!(lu >= 4.5, "{ambiance:?}, {nom} : {lu:.2}");
                }
            }
        }
    }

    #[test]
    fn les_douze_couleurs_de_pseudo_se_lisent() {
        for (ambiance, clair) in [
            (Ambiance::Reglisse, false),
            (Ambiance::Cassis, false),
            (Ambiance::Caramel, false),
            (Ambiance::BleuNuit, false),
            (Ambiance::LaitFraise, true),
        ] {
            let c = Couleurs::resoudre(ambiance, clair);
            let mut faibles = Vec::new();
            for couleur in protocole::Couleur::TOUS {
                let lu = [c.b0, c.b1, c.b2, c.b3, c.pop]
                    .map(|fond| contraste(c.pseudo(*couleur), fond))
                    .into_iter()
                    .fold(f32::MAX, f32::min);
                if lu < 4.5 {
                    faibles.push(format!("{} {lu:.2}", couleur.cle()));
                }
            }
            assert!(faibles.is_empty(), "{ambiance:?} : {faibles:?}");
        }
    }

    #[test]
    fn plus_de_contraste_se_voit_et_ne_nuit_jamais() {
        for (ambiance, clair) in [
            (Ambiance::Cassis, false),
            (Ambiance::Caramel, false),
            (Ambiance::BleuNuit, false),
            (Ambiance::LaitFraise, true),
        ] {
            let maquette = Couleurs::resoudre(ambiance, clair);
            assert_eq!(maquette.contrastees(LECTURE[1]), maquette);
            let lisible = |c: Couleurs| {
                [c.texte, c.secondaire, c.discret, c.erreur].map(|t| contraste(t, c.b2))
            };
            let mut avant = lisible(maquette);
            for cran in [70., 80., 90., 100.] {
                let apres = lisible(maquette.contrastees(cran));
                for (a, b) in avant.iter().zip(apres) {
                    assert!(b >= *a - 0.01, "{ambiance:?} à {cran} : {a:.2} puis {b:.2}");
                }
                avant = apres;
            }
            assert!(avant[2] > 7., "le texte discret passe au niveau AAA : {:.2}", avant[2]);
            assert!(lisible(maquette.contrastees(0.))[0] >= 7., "{ambiance:?} adouci");
        }
    }

    #[test]
    fn le_melange_oklab_suit_le_css() {
        // À mi-chemin en OKLab entre noir et blanc, la luminance linéaire vaut 0,5³.
        let gris = melanger(rgb(0x000000).into(), rgb(0xFFFFFF).into(), 0.5);
        assert_eq!(hexa(gris), 0x636363);
    }

    #[test]
    fn les_cartes_de_la_planche_utilisent_les_jetons_du_client() {
        for (ambiance, fond, accent) in [
            (Ambiance::Reglisse, 0x241225, 0xFF9ECB),
            (Ambiance::LaitFraise, 0xFFFFFF, 0xFF6FAE),
            (Ambiance::Cassis, 0x45143B, 0xFF9ECB),
            (Ambiance::Caramel, 0x3F1F0D, 0xFFB92E),
            (Ambiance::BleuNuit, 0x10225C, 0x55B4FF),
        ] {
            let c = Couleurs::resoudre(ambiance, ambiance == Ambiance::LaitFraise);
            assert_eq!((hexa(c.b2), hexa(c.accent)), (fond, accent));
            assert!(contraste(c.sur_accent, c.accent) >= 4.5);
        }
    }

    #[test]
    fn les_pads_restent_lisibles_dans_les_deux_modes() {
        use CouleurPad::*;
        for clair in [false, true] {
            let c = Couleurs::resoudre(Ambiance::Reglisse, clair);
            for pad in [Ciel, Soleil, Rose, Menthe, Saumon, Lavande] {
                assert!(contraste(c.sur_pad, pad.couleur()) >= 4.5, "{pad:?}");
            }
        }
    }
}
