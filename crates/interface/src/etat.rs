//! Ce que tous les écrans partagent. Chaque écran garde le reste chez lui.
//!
//! Rempli par [`crate::exemple`] tant que `client-reseau` n'existe pas.

use gpui_kit::{App, Context, ImageSource, Pixels, SharedString, Window};
use protocole::{
    Decor, GenreSalon, IdSalon, IdServeur, IdUtilisateur, ImageServeur, Presence, Salon, Serveur,
    Utilisateur,
};

use crate::composants::{EtatAppel, Statut};

/// Ce qui occupe la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ecran {
    /// Connexion ou invitation, sans maquette.
    #[default]
    Connexion,
    Bienvenue(Etape),
    /// Salon texte d'un serveur.
    Texte(IdSalon),
    Vocal(IdSalon),
    /// Regarder le partage de cette personne.
    Partage(IdSalon, IdUtilisateur),
    Amis,
    /// Conversation privée.
    Prive(IdUtilisateur),
    Reglages(PageReglages),
    ReglagesServeur(IdServeur),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Etape {
    #[default]
    Compte,
    Couleur,
    Visage,
    Accessoires,
    Micro,
    Webcam,
    Pret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageReglages {
    #[default]
    Profil,
    Bonhomme,
    VoixEtSon,
    Webcam,
    Partage,
    Apparence,
    Raccourcis,
    Notifications,
    Performances,
    Confidentialite,
}

/// Fenêtre posée par-dessus l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Superposition {
    AjoutSon,
    LancerPartage,
    CreerServeur,
    CreerSalon,
    Inviter,
    Profil(IdUtilisateur),
}

/// Une personne présente dans un salon vocal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Present {
    pub id: IdUtilisateur,
    pub salon: IdSalon,
    /// De 0 à 1.
    pub niveau: f32,
    pub micro_coupe: bool,
    pub enceintes: bool,
    pub partage: bool,
    pub camera: bool,
}

pub struct Etat {
    pub ecran: Ecran,
    /// Écran à retrouver en quittant les réglages.
    pub(crate) precedent: Option<Ecran>,
    pub superposition: Option<Superposition>,
    pub moi: IdUtilisateur,
    pub utilisateurs: Vec<Utilisateur>,
    pub amis: Vec<IdUtilisateur>,
    pub serveurs: Vec<Serveur>,
    /// Serveur montré dans la colonne.
    pub serveur: IdServeur,
    pub salons: Vec<Salon>,
    /// Messages non lus, par salon.
    pub non_lus: Vec<(IdSalon, u32)>,
    pub presents: Vec<Present>,
    /// Le salon vocal où je suis.
    pub vocal: Option<IdSalon>,
    pub appel: EtatAppel,
    pub(crate) avatars: salon::Avatars,
}

impl Etat {
    pub fn new(moi: IdUtilisateur, serveur: IdServeur) -> Self {
        Self {
            ecran: Ecran::default(),
            precedent: None,
            superposition: None,
            moi,
            utilisateurs: Vec::new(),
            amis: Vec::new(),
            serveurs: Vec::new(),
            serveur,
            salons: Vec::new(),
            non_lus: Vec::new(),
            presents: Vec::new(),
            vocal: None,
            appel: EtatAppel::default(),
            avatars: salon::Avatars::default(),
        }
    }

    pub fn aller(&mut self, ecran: Ecran, cx: &mut Context<Self>) {
        if self.ecran == ecran {
            return;
        }
        let reglages = |e| matches!(e, Ecran::Reglages(_) | Ecran::ReglagesServeur(_));
        if reglages(ecran) && !reglages(self.ecran) {
            self.precedent = Some(self.ecran);
        }
        if let Ecran::Texte(id) | Ecran::Vocal(id) = ecran
            && let Some(salon) = self.salon(id)
        {
            self.serveur = salon.serveur;
        }
        if let Ecran::Texte(id) = ecran {
            self.non_lus.retain(|(salon, _)| *salon != id);
        }
        self.ecran = ecran;
        self.superposition = None;
        cx.notify();
    }

    /// Quitte les réglages.
    pub fn revenir(&mut self, cx: &mut Context<Self>) {
        let ecran = self.precedent.take().unwrap_or(Ecran::Amis);
        self.aller(ecran, cx);
    }

    pub fn ouvrir(&mut self, superposition: Superposition, cx: &mut Context<Self>) {
        self.superposition = Some(superposition);
        cx.notify();
    }

    pub fn fermer(&mut self, cx: &mut Context<Self>) {
        self.superposition = None;
        cx.notify();
    }

    /// Rejoint le salon vocal, ou l'ouvre si j'y suis déjà.
    pub fn rejoindre(&mut self, id: IdSalon, cx: &mut Context<Self>) {
        let moi = self.moi;
        self.presents.retain(|p| p.id != moi || p.salon == id);
        if !self.presents.iter().any(|p| p.id == moi) {
            self.presents.push(Present {
                id: moi,
                salon: id,
                niveau: 0.,
                micro_coupe: self.appel.micro_coupe,
                enceintes: false,
                partage: false,
                camera: false,
            });
        }
        self.vocal = Some(id);
        self.aller(Ecran::Vocal(id), cx);
        cx.notify();
    }

    pub fn raccrocher(&mut self, cx: &mut Context<Self>) {
        let moi = self.moi;
        self.presents.retain(|p| p.id != moi);
        self.vocal = None;
        (self.appel.camera, self.appel.partage) = (false, false);
        if matches!(self.ecran, Ecran::Vocal(_) | Ecran::Partage(..)) {
            let texte = self.salons_de(self.serveur, false).next().map(|s| s.id);
            self.aller(texte.map_or(Ecran::Amis, Ecran::Texte), cx);
        }
        cx.notify();
    }

    pub fn couper_micro(&mut self, cx: &mut Context<Self>) {
        self.appel.micro_coupe = !self.appel.micro_coupe;
        let (moi, coupe) = (self.moi, self.appel.micro_coupe);
        for p in self.presents.iter_mut().filter(|p| p.id == moi) {
            (p.micro_coupe, p.niveau) = (coupe, 0.);
        }
        cx.notify();
    }

    pub fn couper_casque(&mut self, cx: &mut Context<Self>) {
        self.appel.casque_coupe = !self.appel.casque_coupe;
        cx.notify();
    }

    pub fn utilisateur(&self, id: IdUtilisateur) -> Option<&Utilisateur> {
        self.utilisateurs.iter().find(|u| u.id == id)
    }

    pub fn nom(&self, id: IdUtilisateur) -> SharedString {
        self.utilisateur(id).map_or("Compte supprimé".into(), |u| u.pseudo.clone().into())
    }

    pub fn salon(&self, id: IdSalon) -> Option<&Salon> {
        self.salons.iter().find(|s| s.id == id)
    }

    pub fn serveur(&self, id: IdServeur) -> Option<&Serveur> {
        self.serveurs.iter().find(|s| s.id == id)
    }

    pub fn salons_de(&self, serveur: IdServeur, vocaux: bool) -> impl Iterator<Item = &Salon> {
        self.salons.iter().filter(move |s| {
            s.serveur == serveur && matches!(s.genre, GenreSalon::Vocal { .. }) == vocaux
        })
    }

    pub fn presents_dans(&self, salon: IdSalon) -> impl Iterator<Item = &Present> {
        self.presents.iter().filter(move |p| p.salon == salon)
    }

    pub fn non_lus(&self, salon: IdSalon) -> u32 {
        self.non_lus.iter().find(|(s, _)| *s == salon).map_or(0, |(_, n)| *n)
    }

    /// Avatar net à cette taille, fusionné une seule fois.
    pub fn avatar(
        &mut self,
        id: IdUtilisateur,
        taille: Pixels,
        parle: bool,
        window: &Window,
    ) -> Option<ImageSource> {
        let bonhomme = self.utilisateur(id)?.bonhomme;
        let pixels = (f32::from(taille) * window.scale_factor()).ceil() as u32;
        self.avatars.obtenir(&bonhomme, parle, pixels).map(ImageSource::Render)
    }
}

pub fn statut(presence: Presence) -> Statut {
    match presence {
        Presence::EnLigne => Statut::EnLigne,
        Presence::Absent | Presence::NePasDeranger => Statut::Absent,
        Presence::Invisible | Presence::HorsLigne => Statut::HorsLigne,
    }
}

/// Icône d'un salon : celle du décor en vocal, `#` en texte.
pub fn icone_salon(salon: &Salon) -> &'static str {
    match salon.genre {
        GenreSalon::Texte => "hash",
        GenreSalon::Vocal { decor: Decor::Salon } => "couch",
        GenreSalon::Vocal { decor: Decor::Campement } => "campfire",
    }
}

macro_rules! png {
    ($chemin:literal) => {{
        static IMAGE: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
            std::sync::LazyLock::new(|| {
                std::sync::Arc::new(gpui_kit::Image::from_bytes(
                    gpui_kit::ImageFormat::Png,
                    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $chemin))
                        .to_vec(),
                ))
            });
        gpui_kit::ImageSource::Image(IMAGE.clone())
    }};
}
#[allow(unused_imports, reason = "les écrans intègrent ainsi leurs images")]
pub(crate) use png;

/// Les quatre images fournies. Une image envoyée viendra de `client-reseau`.
pub fn image_serveur(image: &ImageServeur, _: &App) -> ImageSource {
    match image {
        ImageServeur::Fromage => png!("serveurs/fromage.png"),
        ImageServeur::Canape | ImageServeur::Envoyee(_) => png!("serveurs/canape.png"),
        ImageServeur::Feu => png!("serveurs/feu.png"),
        ImageServeur::Clap => png!("serveurs/clap.png"),
    }
}
