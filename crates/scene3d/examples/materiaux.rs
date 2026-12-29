//! Planche de matières du rendu GPU, à comparer à la même planche dessinée par three.js r160.
//! `materiaux <dossier> [reference.png reference-alpha.png]` puis `materiaux mesure`.
#![allow(clippy::expect_used)]
use std::{fs::File, io::BufWriter, path::Path, sync::Arc, time::Instant};

use glam::DVec3;
use scene3d::{
    couleur::C,
    geometrie::{self as g, Geometrie},
    gpu::{Qualite, Rendu},
    graphe::*,
};

const TAILLE: [u32; 2] = [1200, 800];
const NOMS: [&str; 15] = [
    "grise mate",
    "vernie",
    "métal rugueux",
    "lustrée",
    "irisée",
    "dessin",
    "fourrure",
    "coque",
    "relief",
    "lueur",
    "carte",
    "facettes",
    "verre double",
    "miroir",
    "relief double",
];

fn image(cote: u32, srgb: bool, filtre: Filtre, f: impl Fn(f64, f64) -> [f64; 4]) -> Texture {
    let mut pixels = Vec::new();
    for y in 0..cote {
        for x in 0..cote {
            pixels.extend(f(x.into(), y.into()).map(|v| v.clamp(0., 255.).round() as u8));
        }
    }
    Texture {
        id: numero(),
        version: 0,
        largeur: cote,
        hauteur: cote,
        pixels: Arc::new(pixels),
        srgb,
        repete: true,
        filtre,
    }
}
fn place(i: usize) -> P3 {
    [(i % 5) as f64 * 2. - 4., 4.2 - (i / 5) as f64 * 1.9, 0.]
}

fn planche() -> (Modele, Texture, Vec<Point>) {
    let mut m = Modele::new();
    let relief = m.texture(image(128, false, Filtre::Lisse, |x, y| {
        let v = 128. + 127. * (x * 0.3).sin() * (y * 0.2).sin();
        [v, v, v, 255.]
    }));
    let carte = m.texture(image(64, true, Filtre::Lisse, |x, y| {
        let c = if ((x / 8.).floor() + (y / 8.).floor()) % 2. == 0. { 255. } else { 90. };
        [c, x * 4., y * 4., 255.]
    }));
    let carte = Some(Carte { tex: carte, rep: [2., 1.] });
    let relief = Some(Carte { tex: relief, rep: [3., 2.] });
    let p = |c| Materiau::phys(C(c));
    let mats = [
        Materiau { rugosite: 1., ..p(0x808080) },
        Materiau { rugosite: 0.35, vernis: 1., rugosite_vernis: 0.05, ..p(0xff5a4f) },
        Materiau { rugosite: 0.24, metal: 0.75, ..p(0xffc93c) },
        Materiau {
            rugosite: 0.9,
            lustre: 1.,
            rugosite_lustre: 0.5,
            couleur_lustre: C(0xffb0d0).lineaire(),
            ..p(0x7040c0)
        },
        Materiau { rugosite: 0.2, irisation: 1., ior_irisation: 1.6, metal: 0.3, ..p(0xb0c0e0) },
        Materiau { genre: Genre::Dessin, ..p(0x5cc85c) },
        Materiau {
            genre: Genre::Fourrure {
                couches: 18,
                longueur: 0.12,
                densite: 32.,
                visage: [0., -0.1, 0.4, 0.3],
            },
            ..p(0xe08a40)
        },
        Materiau { genre: Genre::Dessin, ..p(0xffcb2e) },
        Materiau { rugosite: 0.8, relief, force_relief: 1.2, vernis: 0.5, ..p(0x40a0e0) },
        Materiau {
            rugosite: 0.28,
            vernis: 0.7,
            env: 0.5,
            lueur: Some(C(0x8fe6ff).lineaire()),
            emission: C(0x401020).lineaire(),
            ..p(0x6a5acd)
        },
        Materiau { carte, carte_emission: carte, emission: [0.1; 3], ..p(0xffffff) },
        Materiau { facettes: true, rugosite: 0.6, relief, cote: Cote::Double, ..p(0xf0c0a0) },
        Materiau {
            transparent: true,
            opacite: 0.4,
            cote: Cote::Double,
            rugosite: 0.1,
            ..p(0x80ffe0)
        },
        Materiau { rugosite: 0., metal: 1., env: 1., ..p(0xffffff) },
        Materiau { rugosite: 0.7, relief, cote: Cote::Double, ..p(0xd06080) },
    ];
    let boule = m.geo(g::ball(0.8, 40, 28));
    for (i, x) in mats.into_iter().enumerate() {
        let mat = m.mat(x);
        let mut pos = place(i);
        if i == 6 {
            pos[1] += 0.05;
        }
        let n = m.ajoute(RACINE, Objet::Maille { geo: boule, mat }, pos);
        m.n(n).porte_ombre = true;
        m.n(n).recoit_ombre = true;
        m.n(n).rot = Rotation::Xyz([0.3, 0.5, 0.1]);
        if i == 14 {
            // Un miroir retourne le sens des triangles.
            m.n(n).ech = DVec3::new(-1., 1., 0.8);
        }
    }
    let encre = Materiau::basique(C(0x160a1c));
    let encre = m.mat(Materiau { genre: Genre::Coque { epaisseur: 0.05 }, ..encre });
    m.ajoute(RACINE, Objet::Maille { geo: boule, mat: encre }, place(7));

    let sol = m.geo(g::plan(14., 10., 1, 1));
    let mat = m.mat(Materiau { rugosite: 0.8, ..p(0xb09ac8) });
    let n = m.ajoute(RACINE, Objet::Maille { geo: sol, mat }, [0., -0.8, 0.]);
    m.n(n).rot = Rotation::Xyz([-std::f64::consts::FRAC_PI_2, 0., 0.]);
    m.n(n).recoit_ombre = true;

    // Halo additif, fil et panneau transparent devant le sol.
    let halo = m.mat(Materiau {
        transparent: true,
        additif: true,
        opacite: 0.5,
        ecrit_profondeur: false,
        ..Materiau::basique(C(0xffb040))
    });
    let n = m.ajoute(RACINE, Objet::Sprite { mat: halo }, [-3., -0.2, 3.]);
    m.n(n).ech = DVec3::splat(0.7);
    let trait_ = g::fil(&g::boite(0.8, 0.8, 0.8, [1; 3]));
    let trait_ = m.geo(trait_);
    let blanc = m.mat(Materiau::basique(C(0xffffff)));
    m.ajoute(RACINE, Objet::Lignes { geo: trait_, mat: blanc }, [3., -0.2, 3.]);

    let force = |c: u32| C(c).lineaire();
    let hemi = Lumiere::Hemisphere { ciel: force(0xfff4ff), sol: force(0x8a5a8f), force: 1.5 };
    m.ajoute(RACINE, Objet::Lumiere(hemi), [0.; 3]);
    let bord = Lumiere::Directionnelle {
        couleur: force(0xff9ecb),
        force: 1.6,
        cible: [0.; 3],
        ombre: None,
    };
    m.ajoute(RACINE, Objet::Lumiere(bord), [3., 2.5, -3.5]);
    let cle = Lumiere::Directionnelle {
        couleur: force(0xfff3e2),
        force: 2.5,
        cible: [0., 0.5, 1.],
        ombre: Some(Ombre {
            taille: 2048,
            cadre: [-13., 13., 11., -9., 2., 34.],
            biais: -0.0008,
            biais_normale: 0.04,
        }),
    };
    m.ajoute(RACINE, Objet::Lumiere(cle), [-6., 13., 11.]);
    let lampe = Lumiere::Ponctuelle {
        couleur: force(0x60a0ff),
        force: 6.,
        distance: 6.,
        decroissance: 1.6,
    };
    m.ajoute(RACINE, Objet::Lumiere(lampe), [1., 1., 3.]);
    m.maj();

    let atlas = image(512, true, Filtre::Lisse, |x, y| {
        let (u, v) = (x % 128. - 64., y % 128. - 64.);
        let plein = u.hypot(v) < 50. && !(u > 0. && v > 0.);
        [255., 255., 255., if plein { 255. } else { 0. }]
    });
    let points =
        [(-1., 0., 0xff5d8f, 1., 0.), (0., 5., 0xffe27a, 0.6, 0.5), (1., 15., 0x8fe6ff, 0.8, -1.)]
            .map(|(x, forme, c, alpha, angle)| {
                let [r, v, b] = force(c);
                Point {
                    position: [x, -0.2, 3.],
                    taille: 0.6,
                    couleur: [r, v, b, alpha],
                    forme,
                    angle,
                }
            });
    (m, atlas, points.to_vec())
}

fn camera(format: f64) -> Camera {
    Camera {
        position: DVec3::new(0., 4., 17.),
        cible: DVec3::new(0., 2., 0.),
        angle: 25.,
        format,
        pres: 0.5,
        loin: 90.,
    }
}
fn vue<'a>(m: &'a Modele, atlas: &'a Texture, points: &'a [Point], plein: bool) -> Vue<'a> {
    Vue {
        modeles: vec![m],
        points,
        atlas: Some(atlas),
        camera: camera(f64::from(TAILLE[0]) / f64::from(TAILLE[1])),
        fond: plein.then(|| C(0x3a2d58).lineaire()),
        brume: plein.then(|| Brume { couleur: C(0x3a2d58).lineaire(), pres: 14., loin: 30. }),
    }
}

fn rvba(mut p: Vec<u8>) -> Vec<u8> {
    for c in p.as_chunks_mut::<4>().0 {
        c.swap(0, 2);
    }
    p
}
fn ecrit(chemin: &Path, l: u32, h: u32, pixels: &[u8]) {
    let f = BufWriter::new(File::create(chemin).expect("fichier image"));
    let mut e = png::Encoder::new(f, l, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut e = e.write_header().expect("en-tête PNG");
    e.write_image_data(pixels).expect("pixels PNG");
}
fn lit(chemin: &str) -> Vec<u8> {
    let f = std::io::BufReader::new(File::open(chemin).expect("référence"));
    let mut d = png::Decoder::new(f).read_info().expect("PNG");
    let mut v = vec![0; d.output_buffer_size().expect("taille")];
    d.next_frame(&mut v).expect("pixels");
    v
}

/// Numéros des pixels du disque de la sphère `i`.
fn disque(i: usize) -> impl Iterator<Item = usize> {
    let [l, h] = TAILLE.map(f64::from);
    let c = camera(l / h);
    let p = (c.projection() * c.vue()).project_point3(place(i).into());
    let (cx, cy) = ((p.x * 0.5 + 0.5) * l, (0.5 - p.y * 0.5) * h);
    let r = 0.86 * c.projection().y_axis.y / 17. * h / 2.;
    (0..(TAILLE[0] * TAILLE[1]) as usize).filter(move |k| {
        let (x, y) = (k % TAILLE[0] as usize, k / TAILLE[0] as usize);
        (x as f64 - cx).hypot(y as f64 - cy) < r
    })
}
fn moyenne(pixels: &[u8], i: usize) -> [f64; 3] {
    let n = disque(i).count() as f64;
    [0, 1, 2].map(|k| disque(i).map(|p| f64::from(pixels[p * 4 + k])).sum::<f64>() / n)
}

/// Écart moyen par sphère, puis planche « three.js, OndCord, écart × 8 ».
fn compare(nom: &str, dossier: &Path, ici: &[u8], reference: &[u8]) {
    let [l, h] = TAILLE;
    assert_eq!(ici.len(), reference.len(), "tailles différentes");
    let ecart = |i: usize| {
        (0..4).map(|k| f64::from(ici[i + k].abs_diff(reference[i + k]))).sum::<f64>()
            / if nom == "alpha" { 4. } else { 3. }
    };
    println!("{nom} :");
    for (i, texte) in NOMS.iter().enumerate() {
        let e: Vec<_> = disque(i).map(|p| ecart(p * 4)).collect();
        let pire = e.iter().copied().fold(0., f64::max);
        println!(
            "  {texte:<14} moyenne {:.3}  pire {pire:.0}  three.js {:.1?}",
            e.iter().sum::<f64>() / e.len() as f64,
            moyenne(reference, i)
        );
    }
    let tout = (0..(l * h) as usize).map(|i| ecart(i * 4)).sum::<f64>() / f64::from(l * h);
    println!("  image entière  moyenne {tout:.3}");
    let mut cote = Vec::new();
    for y in 0..h as usize {
        let t = l as usize * 4;
        cote.extend_from_slice(&reference[y * t..][..t]);
        cote.extend_from_slice(&ici[y * t..][..t]);
        for x in 0..l as usize {
            let e = (ecart(y * t + x * 4) * 8.).min(255.) as u8;
            cote.extend([e, e, e, 255]);
        }
    }
    ecrit(&dossier.join(format!("comparaison-{nom}.png")), l * 3, h, &cote);
}

/// Une pièce de 180 mailles et `n` persos de 25 mailles, en 1440 × 900.
fn mesure() {
    let taille = [1440, 900];
    let charge = |n: usize| {
        let mut modeles = Vec::new();
        for perso in 0..=n {
            let mut m = Modele::new();
            let piece = perso == 0;
            for i in 0..if piece { 180 } else { 25 } {
                let geo: Geometrie = g::ball(if piece { 0.5 } else { 0.35 }, 48, 32);
                let geo = m.geo(geo);
                let genre = if !piece && i == 0 {
                    Genre::Fourrure { couches: 20, longueur: 0.13, densite: 32., visage: [0.; 4] }
                } else {
                    Genre::Physique
                };
                let mat = m.mat(Materiau {
                    genre,
                    vernis: f32::from(i % 2 == 0),
                    lustre: f32::from(i % 3 == 0),
                    couleur_lustre: [0.5; 3],
                    ..Materiau::phys(C(0x405060 + 0x030507 * i as u32))
                });
                let (a, b) = ((i % 18) as f64, (i / 18) as f64);
                let pos = if piece {
                    [a * 1.1 - 9.5, b * 0.8 - 1., -3. - b * 0.3]
                } else {
                    let x = perso as f64 * 1.8 - 0.9 * (n + 1) as f64;
                    [x + (i % 5) as f64 * 0.25 - 0.5, (i / 5) as f64 * 0.4, 2.]
                };
                let k = m.ajoute(RACINE, Objet::Maille { geo, mat }, pos);
                m.n(k).porte_ombre = true;
                m.n(k).recoit_ombre = true;
            }
            m.maj();
            modeles.push(m);
        }
        modeles
    };
    let (lampes, atlas, points) = planche();
    let mut seules = Modele::new();
    for n in &lampes.noeuds {
        if let Objet::Lumiere(l) = &n.objet {
            seules.ajoute(RACINE, Objet::Lumiere(l.clone()), n.pos.into());
        }
    }
    seules.maj();
    let debut = Instant::now();
    let mut r = Rendu::new().expect("carte graphique");
    println!("{} : ouverture {:.0} ms", r.carte(), debut.elapsed().as_secs_f64() * 1e3);
    for n in [1, 5, 10] {
        for (nom, qualite) in [
            ("pleine", Qualite::default()),
            ("réduite", Qualite { ombres: 1024, fourrure: 0.5, echelle: 0.75 }),
        ] {
            r.qualite = qualite;
            let modeles = charge(n);
            let mut v = vue(&seules, &atlas, &points, true);
            v.modeles.extend(&modeles);
            let debut = Instant::now();
            r.image(&v, taille).expect("image");
            let premiere = debut.elapsed().as_secs_f64() * 1e3;
            // Cadence libre : images rendues par seconde, puis coût sur le processeur.
            let (mut cpu, mut lecture, mut gpu, mut recues, mut images) = (0., 0., 0., 0, 0);
            let debut = Instant::now();
            while recues < 200 {
                let t = Instant::now();
                r.envoie(&v, taille).expect("envoi");
                cpu += t.elapsed().as_secs_f64() * 1e3;
                images += 1;
                while recues < 200 {
                    let t = Instant::now();
                    if r.recupere().is_none() {
                        std::thread::sleep(std::time::Duration::from_micros(200));
                        continue;
                    }
                    lecture += t.elapsed().as_secs_f64() * 1e3;
                    gpu += f64::from(r.duree_gpu().unwrap_or_default());
                    recues += 1;
                    break;
                }
            }
            println!(
                "{n:>2} persos, qualité {nom:<8} première {premiere:.0} ms, envoi {:.2} ms, \
                 lecture {:.2} ms, GPU {:.2} ms, {:.0} images/s",
                cpu / f64::from(images),
                lecture / f64::from(recues),
                gpu / f64::from(recues),
                f64::from(recues) / debut.elapsed().as_secs_f64()
            );
            for m in &modeles {
                r.oublie(m.id);
            }
        }
    }
    println!("Mémoire à relever maintenant, processus {}", std::process::id());
    if std::env::args().nth(2).is_some() {
        std::thread::sleep(std::time::Duration::from_secs(8));
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mesure") {
        return mesure();
    }
    let dossier = Path::new(args.first().map_or(".", String::as_str));
    let (m, atlas, points) = planche();
    let mut r = Rendu::new().expect("carte graphique");
    for (i, nom) in ["fond", "alpha"].into_iter().enumerate() {
        let v = vue(&m, &atlas, &points, i == 0);
        let pixels = rvba(r.image(&v, TAILLE).expect("image"));
        ecrit(&dossier.join(format!("ondcord-{nom}.png")), TAILLE[0], TAILLE[1], &pixels);
        if let Some(reference) = args.get(i + 1) {
            compare(nom, dossier, &pixels, &lit(reference));
        }
    }
    println!("{}, GPU {:?} ms", r.carte(), r.duree_gpu());
}

/// `./outils/compiler.sh test -p scene3d --example materiaux -- --ignored`
#[cfg(test)]
mod tests {
    use super::*;

    /// Couleur moyenne de chaque sphère sur fond plein, relevée avec three.js r160 dans Chromium.
    const THREE: [[f64; 3]; 15] = [
        [114.7, 103.8, 115.1],
        [198.5, 84.7, 91.6],
        [147.9, 111.2, 56.6],
        [117.3, 72.7, 168.8],
        [140.5, 138.9, 170.6],
        [95.6, 167.7, 91.8],
        [201.1, 132.0, 82.4],
        [219.1, 171.9, 53.3],
        [74.4, 134.0, 201.8],
        [130.0, 133.9, 208.0],
        [164.0, 113.0, 106.7],
        [204.1, 161.4, 156.6],
        [111.9, 148.6, 172.4],
        [129.2, 116.3, 142.0],
        [175.7, 90.2, 129.7],
    ];

    #[test]
    #[ignore = "exige une carte graphique"]
    fn planche_comme_three_js() {
        let (mut m, atlas, points) = planche();
        let mut r = Rendu::new().expect("carte graphique");
        let fond = rvba(r.image(&vue(&m, &atlas, &points, true), TAILLE).expect("image"));
        for (i, attendu) in THREE.iter().enumerate() {
            for (a, b) in moyenne(&fond, i).iter().zip(attendu) {
                assert!((a - b).abs() < 1., "{} : {a:.1} au lieu de {b}", NOMS[i]);
            }
        }

        // Une texture redessinée se voit sans rien recréer d'autre.
        let avant = moyenne(&fond, 10);
        let noir = m.textures[1].pixels.iter().enumerate();
        let noir = noir.map(|(i, v)| if i % 4 == 3 { *v } else { 0 }).collect();
        m.textures[1].pixels = Arc::new(noir);
        m.textures[1].version += 1;
        let v = vue(&m, &atlas, &points, true);
        let sombre = rvba(r.image(&v, TAILLE).expect("image"));
        assert!(moyenne(&sombre, 10)[0] < avant[0] - 60.);
        assert!((moyenne(&sombre, 0)[0] - THREE[0][0]).abs() < 1.);

        // Voie sans attente, autre taille, puis modèle oublié et renvoyé.
        r.oublie(m.id);
        r.envoie(&v, [300, 200]).expect("envoi");
        let debut = Instant::now();
        let (l, h, pixels) = loop {
            if let Some(i) = r.recupere() {
                break i;
            }
            assert!(debut.elapsed().as_secs() < 10, "image jamais prête");
        };
        assert_eq!((l, h, pixels.len()), (300, 200, 300 * 200 * 4));

        // Sans fond, le coin est transparent. Une taille nulle est refusée.
        let vide = r.image(&vue(&m, &atlas, &points, false), [64, 64]).expect("image");
        assert_eq!(vide[..4], [0; 4]);
        assert!(r.image(&v, [0, 64]).is_err());
        r.qualite = Qualite { ombres: 0, fourrure: 0.3, echelle: 0.5 };
        assert!(r.image(&v, TAILLE).is_ok());
    }
}
