//! Calculs sans appel au système.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    pub x: u32,
    pub y: u32,
    pub largeur: u32,
    pub hauteur: u32,
}

/// Taille de la source ramenée dans `max` sans la grossir, en nombres pairs (imposé par NV12).
///
/// Jamais moins de 256 x 144 : les encodeurs matériels refusent les images trop petites.
pub fn taille_sortie(source: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let z = zone(source, (max.0.min(source.0), max.1.min(source.1)));
    (z.largeur.max(256), z.hauteur.max(144))
}

/// Place de la source dans la sortie : proportions gardées, bandes noires autour.
pub fn zone(source: (u32, u32), sortie: (u32, u32)) -> Zone {
    let (sl, sh) = (u64::from(source.0.max(1)), u64::from(source.1.max(1)));
    let (l, h) = (u64::from(sortie.0), u64::from(sortie.1));
    let (largeur, hauteur) =
        if sl * h > l * sh { (l, (l * sh + sl / 2) / sl) } else { ((h * sl + sh / 2) / sh, h) };
    let pair = |v: u64| (v as u32 & !1).max(2);
    let (largeur, hauteur) = (pair(largeur), pair(hauteur));
    Zone {
        x: (sortie.0.saturating_sub(largeur) / 2) & !1,
        y: (sortie.1.saturating_sub(hauteur) / 2) & !1,
        largeur,
        hauteur,
    }
}

/// Limite le nombre d'images par seconde d'une source plus rapide, sans rien perdre d'une source à
/// la bonne vitesse dont les images arrivent un peu irrégulièrement. Temps en centaines de ns.
pub struct Cadence {
    intervalle: i64,
    prochaine: i64,
}

impl Cadence {
    pub fn new(images_par_seconde: u32) -> Self {
        Self { intervalle: 10_000_000 / i64::from(images_par_seconde.max(1)), prochaine: 0 }
    }

    fn tolerance(&self) -> i64 {
        self.intervalle / 4
    }

    /// Moment à partir duquel une nouvelle image peut partir.
    pub fn echeance(&self) -> i64 {
        self.prochaine - self.tolerance()
    }

    pub fn emise(&mut self, instant: i64) {
        self.prochaine = self.prochaine.max(instant - self.tolerance()) + self.intervalle;
    }
}

/// Limite les images clés sur demande.
///
/// Quand WebRTC saute une image, le SDK bloque la suite et redemande une clé à chaque image. Sur un
/// réseau encombré, répondre à toutes ferait jusqu'à 30 clés par seconde et entretiendrait
/// l'encombrement. Une demande ignorée revient d'elle-même tant qu'elle est utile.
pub struct LimiteCles {
    prochaine: i64,
}

impl LimiteCles {
    /// En centaines de ns.
    const ECART: i64 = 5_000_000;

    pub fn new() -> Self {
        Self { prochaine: i64::MIN }
    }

    /// Vrai si une image clé peut partir maintenant.
    pub fn accorder(&mut self, instant: i64) -> bool {
        let accordee = instant >= self.prochaine;
        if accordee {
            self.prochaine = instant + Self::ECART;
        }
        accordee
    }
}

/// Débit à appliquer, ou `None` si l'écart avec le débit actuel ne vaut pas un réglage.
pub fn nouveau_debit(demande: u64, actuel: u32, max: u32) -> Option<u32> {
    let voulu = demande.clamp(300_000, u64::from(max).max(300_000)) as u32;
    (voulu.abs_diff(actuel) > actuel / 20).then_some(voulu)
}

/// Moyenne, 95e centile et maximum.
pub fn resumer(mesures: &mut [u32]) -> (u32, u32, u32) {
    mesures.sort_unstable();
    let Some(&max) = mesures.last() else { return (0, 0, 0) };
    let somme: u64 = mesures.iter().map(|&m| u64::from(m)).sum();
    ((somme / mesures.len() as u64) as u32, mesures[(mesures.len() - 1) * 95 / 100], max)
}

/// Amplitude d'une fréquence dans un signal, de 0 à 1 (algorithme de Goertzel).
pub fn amplitude(signal: &[f32], frequence: f32, echantillonnage: f32) -> f32 {
    let coefficient = 2.0 * f64::from(std::f32::consts::TAU * frequence / echantillonnage).cos();
    let (mut s1, mut s2) = (0.0f64, 0.0f64);
    for &x in signal {
        (s1, s2) = (f64::from(x) + coefficient * s1 - s2, s1);
    }
    let puissance = s1 * s1 + s2 * s2 - coefficient * s1 * s2;
    (2.0 * puissance.max(0.0).sqrt() / signal.len().max(1) as f64) as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choix {
    Ecran(usize),
    Fenetre(usize),
    Synthese,
}

/// `ecran:0`, `fenetre:0x1a2b` ou `synthese`.
pub fn choix(texte: &str) -> Option<Choix> {
    match texte.split_once(':') {
        Some(("ecran", n)) => n.parse().ok().map(Choix::Ecran),
        Some(("fenetre", n)) => {
            usize::from_str_radix(n.trim_start_matches("0x"), 16).ok().map(Choix::Fenetre)
        }
        None if texte == "synthese" => Some(Choix::Synthese),
        _ => None,
    }
}

/// Code de touche virtuelle : F1 à F24, lettre, chiffre ou code hexadécimal comme 0x14.
pub fn touche(nom: &str) -> Option<u16> {
    let nom = nom.to_ascii_uppercase();
    if let Some(code) = nom.strip_prefix("0X") {
        return u16::from_str_radix(code, 16).ok().filter(|c| (1..255).contains(c));
    }
    match nom.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => Some(u16::from(*c)),
        [b'F', ..] => nom[1..].parse().ok().filter(|n| (1..=24).contains(n)).map(|n: u16| 0x6f + n),
        _ => None,
    }
}

/// Appui (`true`) ou relâchement (`false`) d'après les drapeaux de Raw Input. `None` pour la
/// répétition d'une touche tenue.
pub fn changement(drapeaux: u16, appuyee: bool) -> Option<bool> {
    let relachee = drapeaux & 1 != 0;
    (relachee == appuyee).then_some(!relachee)
}

/// Remplace chaque secret par `***`.
pub fn masquer(texte: &str, secrets: &[&str]) -> String {
    secrets
        .iter()
        .filter(|s| !s.is_empty())
        .fold(texte.to_owned(), |texte, secret| texte.replace(secret, "***"))
}

/// En-tête d'un fichier WAV en 48 kHz, stéréo, 16 bits.
pub fn en_tete_wav(octets: u32) -> Vec<u8> {
    let mut e = Vec::with_capacity(44);
    e.extend(b"RIFF");
    e.extend((36 + octets).to_le_bytes());
    e.extend(b"WAVEfmt ");
    e.extend(16u32.to_le_bytes());
    e.extend(1u16.to_le_bytes());
    e.extend(2u16.to_le_bytes());
    e.extend(48_000u32.to_le_bytes());
    e.extend(192_000u32.to_le_bytes());
    e.extend(4u16.to_le_bytes());
    e.extend(16u16.to_le_bytes());
    e.extend(b"data");
    e.extend(octets.to_le_bytes());
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles() {
        let max = (1920, 1080);
        assert_eq!(taille_sortie((1920, 1080), max), max);
        assert_eq!(taille_sortie((2560, 1440), max), max);
        assert_eq!(taille_sortie((3840, 2160), max), max);
        assert_eq!(taille_sortie((3440, 1440), max), (1920, 804));
        assert_eq!(taille_sortie((1080, 1920), max), (608, 1080));
        assert_eq!(taille_sortie((1281, 721), max), (1280, 720));
        assert_eq!(taille_sortie((10, 10), max), (256, 144));
        assert_eq!(taille_sortie((0, 0), max), (256, 144));
    }

    #[test]
    fn zones() {
        let sortie = (1920, 1080);
        assert_eq!(zone((2560, 1440), sortie), Zone { x: 0, y: 0, largeur: 1920, hauteur: 1080 });
        assert_eq!(zone((1000, 1000), sortie), Zone { x: 420, y: 0, largeur: 1080, hauteur: 1080 });
        assert_eq!(zone((4000, 1000), sortie), Zone { x: 0, y: 300, largeur: 1920, hauteur: 480 });
        for source in [(1, 5000), (5000, 1), (333, 777), (1919, 1079)] {
            let z = zone(source, sortie);
            assert!(z.x + z.largeur <= 1920 && z.y + z.hauteur <= 1080, "{source:?} {z:?}");
        }
    }

    /// Nombre d'images gardées sur 10 secondes, avec une image en attente au plus.
    fn simuler(hertz: f64) -> i32 {
        let mut cadence = Cadence::new(60);
        let (mut gardees, mut attente) = (0, false);
        let periode = 1e7 / hertz;
        for n in 0..(hertz * 10.0) as i64 {
            let gigue = [0, 9_000, -7_000, 3_000][n as usize % 4];
            let instant = 1_000_000 + (n as f64 * periode) as i64 + gigue;
            // Une image gardée en réserve part à l'échéance si aucune autre n'arrive avant.
            if attente && cadence.echeance() <= instant {
                cadence.emise(cadence.echeance());
                gardees += 1;
            }
            attente = instant < cadence.echeance();
            if !attente {
                cadence.emise(instant);
                gardees += 1;
            }
        }
        gardees
    }

    #[test]
    fn cadence() {
        assert_eq!(simuler(60.0), 600);
        assert_eq!(simuler(59.94), 599);
        assert_eq!(simuler(30.0), 300);
        for hertz in [75.0, 120.0, 144.0, 165.0, 240.0] {
            let gardees = simuler(hertz);
            assert!((597..=603).contains(&gardees), "{hertz} Hz : {gardees}");
        }
    }

    #[test]
    fn cles_limitees() {
        let mut limite = LimiteCles::new();
        // Une demande par image pendant 2 secondes à 60 images par seconde.
        let accordees = (0..120).filter(|n| limite.accorder(n * 166_667)).count();
        assert_eq!(accordees, 4);
        // Après un silence, la réponse est immédiate.
        assert!(limite.accorder(1_000_000_000));
        assert!(!limite.accorder(1_000_000_001));
    }

    #[test]
    fn debit() {
        assert_eq!(nouveau_debit(20_000_000, 8_000_000, 8_000_000), None);
        assert_eq!(nouveau_debit(7_900_000, 8_000_000, 8_000_000), None);
        assert_eq!(nouveau_debit(3_000_000, 8_000_000, 8_000_000), Some(3_000_000));
        assert_eq!(nouveau_debit(0, 8_000_000, 8_000_000), Some(300_000));
    }

    #[test]
    fn statistiques() {
        assert_eq!(resumer(&mut []), (0, 0, 0));
        assert_eq!(resumer(&mut [5]), (5, 5, 5));
        let mut cent: Vec<u32> = (1..=100).rev().collect();
        assert_eq!(resumer(&mut cent), (50, 95, 100));
    }

    #[test]
    fn goertzel_isole_une_frequence() {
        let onde = |f: f32, a: f32| {
            move |n: usize| a * (std::f32::consts::TAU * f * n as f32 / 48_000.0).sin()
        };
        let (ton, bruit) = (onde(1000.0, 0.1), onde(440.0, 0.5));
        let signal: Vec<f32> = (0..48_000).map(|n| ton(n) + bruit(n)).collect();
        assert!((amplitude(&signal, 1000.0, 48_000.0) - 0.1).abs() < 0.002);
        let signal: Vec<f32> = (0..48_000).map(bruit).collect();
        assert!(amplitude(&signal, 1000.0, 48_000.0) < 0.001);
        assert_eq!(amplitude(&[], 1000.0, 48_000.0), 0.0);
    }

    #[test]
    fn touches() {
        assert_eq!(touche("f8"), Some(0x77));
        assert_eq!(touche("F24"), Some(0x87));
        assert_eq!(touche("a"), Some(0x41));
        assert_eq!(touche("0x14"), Some(0x14));
        assert_eq!(touche("f"), Some(0x46));
        for refusee in ["F0", "F25", "é", "", "0x0", "Maj"] {
            assert_eq!(touche(refusee), None, "{refusee}");
        }
        assert_eq!(changement(0, false), Some(true));
        assert_eq!(changement(0, true), None);
        assert_eq!(changement(1, true), Some(false));
        assert_eq!(changement(3, false), None);
    }

    #[test]
    fn sources() {
        assert_eq!(choix("ecran:1"), Some(Choix::Ecran(1)));
        assert_eq!(choix("fenetre:0x1A2b"), Some(Choix::Fenetre(0x1a2b)));
        assert_eq!(choix("synthese"), Some(Choix::Synthese));
        for refuse in ["ecran", "ecran:-1", "fenetre:", "fenetre:zz", ""] {
            assert_eq!(choix(refuse), None, "{refuse}");
        }
    }

    #[test]
    fn secrets() {
        let texte =
            masquer("échec sur wss://maison.fr?access_token=abc", &["maison.fr", "abc", ""]);
        assert_eq!(texte, "échec sur wss://***?access_token=***");
    }

    #[test]
    fn wav() {
        let e = en_tete_wav(192_000);
        assert_eq!((e.len(), &e[36..40]), (44, &b"data"[..]));
    }
}
