use crate::apm::*;
use crate::banc::*;

pub fn lancer(v: Voix) {
    let l = LIVRAISON;
    let avec = |ms: usize, f: &dyn Fn(&mut ReglageAec)| {
        let mut a = AEC_WEBRTC;
        f(&mut a);
        let mut l = LIVRAISON;
        l.montage.apm.aec = Some(a);
        l.montage.prefiltre_ms = ms;
        l
    };
    let masque = |r: &mut ReglageAec, g: f32| {
        r.voix_transparent_grave *= g;
        r.voix_supprime_grave *= g;
        r.voix_transparent_aigu *= g;
        r.voix_supprime_aigu *= g;
    };
    let mut cas: Vec<(String, Livraison)> = vec![("sdk".into(), l)];
    let sel = std::env::var("CAS").unwrap_or_default();
    let mut s = l;
    s.montage.compenser = false;
    if sel.contains('a') {
        cas.push(("sans gigue".into(), Livraison { gigue: 0.0, ..l }));
        cas.push(("sans comp".into(), s));
        cas.push(("sans gigue ni comp".into(), Livraison { gigue: 0.0, ..s }));
        for ms in [0.0, 2.0, 10.0] {
            let mut x = l;
            x.montage.marge_ms = ms;
            cas.push((format!("marge {ms}"), x));
        }
    }
    if sel.contains('p') {
        for ms in [0, 60, 100, 150, 200] {
            if ms > 0 {
                cas.push((format!("pre {ms}"), avec(ms, &|_| {})));
            }
            cas.push((format!("pre {ms} rev.5"), avec(ms, &|r| r.reverberation = 0.5)));
            cas.push((
                format!("pre {ms} rev.5 mask3"),
                avec(ms, &|r| {
                    r.reverberation = 0.5;
                    masque(r, 3.0)
                }),
            ));
        }
        cas.push((
            "rev.3".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
            }),
        ));
        cas.push((
            "rev.3 mask3".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
                masque(r, 3.0)
            }),
        ));
        cas.push((
            "rev.3 mask3 f20".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
                r.filtre_blocs = 20;
                masque(r, 3.0)
            }),
        ));
        cas.push((
            "rev.3 mask3 f30".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
                r.filtre_blocs = 30;
                masque(r, 3.0)
            }),
        ));
        cas.push((
            "rev.3 m3 f30 e16".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
                r.filtre_blocs = 30;
                r.erle_max_grave = 16.0;
                r.erle_max_aigu = 8.0;
                masque(r, 3.0)
            }),
        ));
        cas.push((
            "rev.1 mask3".into(),
            avec(0, &|r| {
                r.reverberation = 0.1;
                masque(r, 3.0)
            }),
        ));
        cas.push((
            "rev.3 mask6".into(),
            avec(0, &|r| {
                r.reverberation = 0.3;
                masque(r, 6.0)
            }),
        ));
    }
    if sel.contains('t') {
        for ms in [0.0, 2.0, 5.0, 10.0] {
            for t in 0..3 {
                let prise = jouer(&MOYEN, &v, t);
                let mut x = l;
                x.montage.marge_ms = ms;
                let (b, _) = passer_b(&prise.joue, &prise.micro, 0.0, x);
                eprintln!("marge {ms} tirage {t} : {:?}", mesurer(&MOYEN, &prise, &b).echo);
            }
        }
        return;
    }
    let scenes: Vec<Scene> =
        [0usize, 1, 2, 3, 4, 9].iter().map(|i| six_tests()[*i].clone()).collect();
    const N: u64 = 8;
    let prises: Vec<Vec<Prise>> = std::thread::scope(|p| {
        let fils: Vec<_> = scenes
            .iter()
            .map(|s| {
                let v = &v;
                p.spawn(move || (0..N).map(|t| jouer(s, v, t)).collect::<Vec<_>>())
            })
            .collect();
        fils.into_iter().map(|f| f.join().unwrap()).collect()
    });
    print!("{:<20}", "mediane (pire)");
    for s in &scenes {
        print!("|{:<28}", &s.nom[..s.nom.len().min(26)]);
    }
    println!("\n{:<20}{}", "", "| ote(pire)reste  conv stoi ha%".repeat(scenes.len()));
    for paquet in cas.chunks(8) {
        let lignes: Vec<String> = std::thread::scope(|p| {
            let fils: Vec<_> = paquet
                .iter()
                .map(|(nom, l)| {
                    let (scenes, prises) = (&scenes, &prises);
                    p.spawn(move || {
                        let mut t = format!("{nom:<20}");
                        for (s, prises) in scenes.iter().zip(prises) {
                            let m: Vec<Bilan> = prises
                                .iter()
                                .map(|prise| {
                                    let (b, _) = passer_b(&prise.joue, &prise.micro, s.derive, *l);
                                    mesurer(s, prise, &b)
                                })
                                .collect();
                            let q = |f: &dyn Fn(&Bilan) -> f32, k: usize| {
                                let mut x: Vec<f32> = m.iter().map(f).collect();
                                x.sort_by(f32::total_cmp);
                                x[k]
                            };
                            let mid = N as usize / 2;
                            t += &format!(
                                "|{:>4.0} ({:>2.0}){:>5.0}{:>6.1}{:>5.2}{:>4.0}",
                                q(&|b| b.echo, mid),
                                q(&|b| b.echo, 0),
                                q(&|b| b.reste, mid),
                                q(&|b| b.convergence.unwrap_or(99.0), mid),
                                q(&|b| b.voix.map_or(0.0, |v| v.intelligible), mid),
                                q(&|b| b.voix.map_or(0.0, |v| v.hachee), mid)
                            );
                        }
                        t
                    })
                })
                .collect();
            fils.into_iter().map(|f| f.join().unwrap()).collect()
        });
        for l in lignes {
            println!("{l}");
        }
    }
}
