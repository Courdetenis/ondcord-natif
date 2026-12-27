//! Ce que la capture d'écran, le son et la webcam demandent tous les trois à PipeWire.

use std::{io::Cursor, sync::mpsc, thread::JoinHandle};

use anyhow::{Context, Result, anyhow, ensure};
use livekit as _;
use media_api::ImageVideo;
use pipewire::{
    self as pw,
    spa::{
        param::{ParamType, format::FormatProperties},
        pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value, serialize::PodSerializer},
        sys as spa_sys,
        utils::{Choice, ChoiceEnum, ChoiceFlags, Fraction, Id, Rectangle, SpaTypes},
    },
};

unsafe extern "C" {
    /// `webrtc::InitializePipeWire()`, dans libwebrtc.a.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialiser_pipewire() -> bool;
}

/// À appeler avant toute fonction de PipeWire.
///
/// libwebrtc.a définit ses propres `pw_init`, `pw_stream_new` et autres, qui prennent la place de
/// ceux de libpipewire dans le binaire. Ils valent zéro tant que WebRTC ne les a pas remplis : sans
/// cet appel, `pw::init()` saute à l'adresse 0. Le module `natif` de la crate `audio` fait de même.
pub fn initialiser() -> Result<()> {
    // SAFETY: fonction sans argument, protégée par WebRTC contre les appels simultanés.
    ensure!(unsafe { webrtc_initialiser_pipewire() }, "libpipewire-0.3 est introuvable");
    pw::init();
    Ok(())
}

pub enum Ordre {
    Arreter,
    /// Le partage a pris fin en dehors de nous.
    Terminer,
    /// Dernière image, réduite.
    Apercu(mpsc::Sender<ImageVideo>),
}

/// Pourquoi une capture d'images s'arrête.
pub enum Fin {
    Demandee,
    /// Fenêtre fermée, appareil débranché, partage arrêté par le bureau.
    Subie(Option<anyhow::Error>),
}

/// Un fil qui fait tourner une boucle PipeWire. Le lâcher l'arrête et l'attend.
pub struct Fil {
    ordres: pw::channel::Sender<Ordre>,
    fil: Option<JoinHandle<()>>,
}

impl Fil {
    /// Attend que `travail` se déclare prêt, ou échoue avant.
    pub fn lancer(
        nom: &str,
        (ordres, recus): (pw::channel::Sender<Ordre>, pw::channel::Receiver<Ordre>),
        travail: impl FnOnce(pw::channel::Receiver<Ordre>, &dyn Fn()) -> Result<()> + Send + 'static,
    ) -> Result<Self> {
        let (dire, reponse) = mpsc::channel();
        let titre = nom.to_owned();
        let fil = std::thread::Builder::new().name(nom.to_owned()).spawn(move || {
            let pret = || drop(dire.send(Ok(())));
            if let Err(e) = initialiser().and_then(|()| travail(recus, &pret)) {
                tracing::warn!("{titre} : {e:#}");
                let _ = dire.send(Err(e));
            }
        })?;
        let fil = Self { ordres, fil: Some(fil) };
        reponse.recv().context("le fil PipeWire s'est arrêté")??;
        Ok(fil)
    }

    pub fn ordonner(&self, ordre: Ordre) {
        let _ = self.ordres.send(ordre);
    }
}

impl Drop for Fil {
    fn drop(&mut self) {
        self.ordonner(Ordre::Arreter);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

pub fn id(valeur: u32) -> Value {
    Value::Id(Id(valeur))
}

/// Le premier est préféré.
pub fn un_parmi<const N: usize>(tous: [u32; N]) -> Value {
    Value::Choice(ChoiceValue::Id(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Enum { default: Id(tous[0]), alternatives: tous.map(Id).to_vec() },
    )))
}

pub fn propriete(cle: FormatProperties, valeur: Value) -> Property {
    Property::new(cle.as_raw(), valeur)
}

/// Un modificateur DMA-BUF parmi ceux-ci. C'est la source qui tranche.
pub fn modificateurs(tous: Vec<i64>) -> Property {
    Property {
        key: FormatProperties::VideoModifier.as_raw(),
        flags: PropertyFlags::MANDATORY | PropertyFlags::DONT_FIXATE,
        value: Value::Choice(ChoiceValue::Long(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Enum { default: tous.first().copied().unwrap_or(0), alternatives: tous },
        ))),
    }
}

pub fn rectangles(prefere: (u32, u32), max: (u32, u32)) -> Value {
    let r = |(width, height)| Rectangle { width, height };
    Value::Choice(ChoiceValue::Rectangle(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range { default: r(prefere), min: r((1, 1)), max: r(max) },
    )))
}

pub fn cadences(min: u32, max: u32) -> Value {
    let f = |num| Fraction { num, denom: 1 };
    Value::Choice(ChoiceValue::Fraction(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range { default: f(max), min: f(min), max: f(max) },
    )))
}

/// `types` : masque de `1 << SPA_DATA_…`.
pub fn tampons(nombre: i32, types: i32) -> Result<Vec<u8>> {
    let choix = |c| Value::Choice(ChoiceValue::Int(Choice(ChoiceFlags::empty(), c)));
    objet(
        SpaTypes::ObjectParamBuffers,
        ParamType::Buffers,
        vec![
            Property::new(
                spa_sys::SPA_PARAM_BUFFERS_buffers,
                choix(ChoiceEnum::Range { default: nombre, min: 2, max: 8 }),
            ),
            Property::new(
                spa_sys::SPA_PARAM_BUFFERS_dataType,
                choix(ChoiceEnum::Flags { default: types, flags: vec![] }),
            ),
        ],
    )
}

/// Demande la date de capture de chaque image.
pub fn entete() -> Result<Vec<u8>> {
    let taille = size_of::<spa_sys::spa_meta_header>() as i32;
    objet(
        SpaTypes::ObjectParamMeta,
        ParamType::Meta,
        vec![
            Property::new(spa_sys::SPA_PARAM_META_type, id(spa_sys::SPA_META_Header)),
            Property::new(spa_sys::SPA_PARAM_META_size, Value::Int(taille)),
        ],
    )
}

pub fn objet(genre: SpaTypes, id: ParamType, properties: Vec<Property>) -> Result<Vec<u8>> {
    let objet = Value::Object(Object { type_: genre.as_raw(), id: id.as_raw(), properties });
    let fini = PodSerializer::serialize(Cursor::new(Vec::new()), &objet)
        .map_err(|e| anyhow!("paramètre PipeWire : {e:?}"))?;
    Ok(fini.0.into_inner())
}

pub fn pod(octets: &[u8]) -> Result<&Pod> {
    Pod::from_bytes(octets).context("paramètre PipeWire invalide")
}

/// Date de l'image en microsecondes, sur l'horloge monotone : celle de la source si elle la donne.
///
/// # Safety
/// `tampon` vient de `dequeue_raw_buffer` et n'est pas encore rendu.
pub unsafe fn horodatage_us(tampon: *mut pw::sys::pw_buffer) -> i64 {
    // SAFETY: PipeWire garantit `n_metas` entrées valides, et celle d'en-tête a le bon type.
    let date = unsafe {
        let brut = &*(*tampon).buffer;
        let metas: &[spa_sys::spa_meta] = if brut.metas.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(brut.metas, brut.n_metas as usize)
        };
        metas
            .iter()
            .find(|m| m.type_ == spa_sys::SPA_META_Header)
            .map_or(0, |m| (*m.data.cast::<spa_sys::spa_meta_header>()).pts)
    };
    if date > 0 { date / 1000 } else { maintenant_us() }
}

pub fn maintenant_us() -> i64 {
    // SAFETY: écrit dans une structure locale.
    let t = unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
        t
    };
    t.tv_sec * 1_000_000 + t.tv_nsec / 1000
}
