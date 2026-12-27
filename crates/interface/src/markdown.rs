//! Markdown simple des messages : gras, italique, code, listes, citations, liens et mentions.
//!
//! Aucun HTML n'est interprété : ce qui n'est pas reconnu reste affiché tel quel. L'analyse ne
//! s'appelle jamais elle-même : un message hostile ne peut pas faire déborder la pile.

use std::ops::Range;

use protocole::IdUtilisateur;

/// Retrait maximal d'une liste.
const NIVEAU_MAX: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marque {
    pub gras: bool,
    pub italique: bool,
    pub code: bool,
    /// Entre `||` : caché tant qu'on ne le révèle pas.
    pub masque: bool,
    /// Toujours une adresse acceptée par [`lien_sur`].
    pub lien: Option<String>,
    pub mention: Option<Mention>,
}

/// `<@42>`, `<@tous>` ou `<@ici>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mention {
    Personne(IdUtilisateur),
    Tous,
    Ici,
}

/// Texte à afficher et passages à styler, triés et sans recouvrement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Texte {
    pub contenu: String,
    pub marques: Vec<(Range<usize>, Marque)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bloc {
    Paragraphe(Texte),
    Citation(Texte),
    Element { niveau: u8, puce: String, texte: Texte },
    Code(String),
}

/// Seules les adresses `http` et `https` s'ouvrent. Les espaces, les caractères de contrôle et ceux
/// qui inversent le sens d'écriture, qui maquilleraient l'adresse, sont refusés.
pub fn lien_sur(url: &str) -> bool {
    let minuscules = url.to_ascii_lowercase();
    let reste = minuscules.strip_prefix("http://").or_else(|| minuscules.strip_prefix("https://"));
    reste.is_some_and(|r| !r.is_empty() && !r.starts_with('/'))
        && !url.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

/// Découpe un message. `nom` donne le pseudo d'une personne mentionnée.
pub fn analyser(source: &str, nom: impl Fn(IdUtilisateur) -> Option<String>) -> Vec<Bloc> {
    let lignes: Vec<&str> = source.lines().collect();
    let mut blocs = Vec::new();
    let (mut paragraphe, mut citation) = (Vec::new(), Vec::new());
    // Les lignes de texte et de citation qui se suivent forment un seul bloc.
    let vider = |blocs: &mut Vec<Bloc>, paragraphe: &mut Vec<&str>, citation: &mut Vec<&str>| {
        let texte = paragraphe.join("\n");
        if !texte.trim().is_empty() {
            blocs.push(Bloc::Paragraphe(en_ligne(texte.trim_matches('\n'), &nom)));
        }
        if !citation.is_empty() {
            blocs.push(Bloc::Citation(en_ligne(&citation.join("\n"), &nom)));
        }
        paragraphe.clear();
        citation.clear();
    };

    let mut i = 0;
    while let Some(&ligne) = lignes.get(i) {
        i += 1;
        if let Some(langue) = ligne.trim().strip_prefix("```")
            && !langue.contains('`')
            && let Some(fin) = lignes[i..].iter().position(|l| l.trim() == "```")
        {
            vider(&mut blocs, &mut paragraphe, &mut citation);
            blocs.push(Bloc::Code(lignes[i..i + fin].join("\n")));
            i += fin + 1;
        } else if let Some(cite) = ligne.strip_prefix("> ").or_else(|| (ligne == ">").then_some(""))
        {
            if !paragraphe.is_empty() {
                vider(&mut blocs, &mut paragraphe, &mut citation);
            }
            citation.push(cite);
        } else if let Some((niveau, puce, texte)) = element(ligne) {
            vider(&mut blocs, &mut paragraphe, &mut citation);
            blocs.push(Bloc::Element { niveau, puce, texte: en_ligne(texte, &nom) });
        } else {
            if !citation.is_empty() {
                vider(&mut blocs, &mut paragraphe, &mut citation);
            }
            paragraphe.push(ligne);
        }
    }
    vider(&mut blocs, &mut paragraphe, &mut citation);
    blocs
}

/// `- texte`, `* texte` ou `12. texte`.
fn element(ligne: &str) -> Option<(u8, String, &str)> {
    let reste = ligne.trim_start_matches(' ');
    let niveau = ((ligne.len() - reste.len()) / 2).min(NIVEAU_MAX) as u8;
    if let Some(texte) = reste.strip_prefix("- ").or_else(|| reste.strip_prefix("* ")) {
        return Some((niveau, "•".into(), texte));
    }
    let chiffres = reste.len() - reste.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let texte = reste[chiffres..].strip_prefix(". ")?;
    (1..=9).contains(&chiffres).then(|| (niveau, format!("{}.", &reste[..chiffres]), texte))
}

impl Texte {
    fn ajouter(&mut self, morceau: &str, marque: &Marque) {
        let debut = self.contenu.len();
        self.contenu.push_str(morceau);
        if morceau.is_empty() || *marque == Marque::default() {
            return;
        }
        match self.marques.last_mut() {
            Some((plage, derniere)) if plage.end == debut && derniere == marque => {
                plage.end = self.contenu.len();
            }
            _ => self.marques.push((debut..self.contenu.len(), marque.clone())),
        }
    }
}

/// Styles à l'intérieur d'un bloc.
fn en_ligne(source: &str, nom: &impl Fn(IdUtilisateur) -> Option<String>) -> Texte {
    let mut texte = Texte::default();
    let mut marque = Marque::default();
    // Une fermeture introuvable le reste pour la suite : une seule recherche infructueuse par signe.
    let mut sans_fermeture = [false; 4];
    let mut i = 0;
    let mut precedent: Option<char> = None;

    while let Some(c) = source[i..].chars().next() {
        let reste = &source[i..];
        let mut pris = c.len_utf8();

        if c == '\\'
            && let Some(signe) = reste[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            texte.ajouter(signe.encode_utf8(&mut [0; 4]), &marque);
            pris += 1;
        } else if c == '`' {
            let n = reste.len() - reste.trim_start_matches('`').len();
            let signes = &reste[..n];
            match reste[n..].find(signes).filter(|&fin| fin > 0) {
                Some(fin) => {
                    texte.ajouter(&reste[n..n + fin], &Marque { code: true, ..marque.clone() });
                    pris = 2 * n + fin;
                }
                None => {
                    texte.ajouter(signes, &marque);
                    pris = n;
                }
            }
        } else if let Some(cache) = reste.strip_prefix("||")
            && !sans_fermeture[3]
            && let Some(fin) = {
                let fin = cache.find("||");
                sans_fermeture[3] = fin.is_none();
                fin.filter(|&fin| fin > 0)
            }
        {
            // shortcut: pas de gras ni de lien à l'intérieur d'un passage caché.
            texte.ajouter(&cache[..fin], &Marque { masque: true, ..marque.clone() });
            pris = fin + 4;
        } else if let Some((qui, longueur)) = mention(reste) {
            // Les espaces fines tiennent lieu de marge au surlignage.
            let pseudo = match qui {
                Mention::Personne(id) => nom(id).unwrap_or_else(|| "inconnu".into()),
                Mention::Tous => "tous".into(),
                Mention::Ici => "ici".into(),
            };
            let libelle = format!("\u{2009}@{pseudo}\u{2009}");
            texte.ajouter(&libelle, &Marque { mention: Some(qui), ..marque.clone() });
            pris = longueur;
        } else if c == '['
            && let Some((libelle, url, longueur)) = lien_nomme(reste)
        {
            texte.ajouter(libelle, &Marque { lien: Some(url.into()), ..marque.clone() });
            pris = longueur;
        } else if matches!(c, 'h' | 'H')
            && !precedent.is_some_and(char::is_alphanumeric)
            && let Some(url) = adresse(reste)
        {
            texte.ajouter(url, &Marque { lien: Some(url.into()), ..marque.clone() });
            pris = url.len();
        } else if c == '*' || c == '_' {
            let double = reste.starts_with("**");
            let (signe, rang) = match (double, c) {
                (true, _) => ("**", 0),
                (false, '*') => ("*", 1),
                _ => ("_", 2),
            };
            pris = signe.len();
            let suite = &reste[pris..];
            let actif = if double { &mut marque.gras } else { &mut marque.italique };
            // `_` au milieu d'un mot (`nom_de_fichier`) n'est pas un style.
            let mot = |c: Option<char>| signe == "_" && c.is_some_and(char::is_alphanumeric);
            if *actif && precedent.is_some_and(|p| !p.is_whitespace()) && !mot(suite.chars().next())
            {
                *actif = false;
            } else if !*actif
                && !mot(precedent)
                && suite.starts_with(|c: char| !c.is_whitespace())
                && !sans_fermeture[rang]
            {
                if ferme(suite, signe) {
                    *actif = true;
                } else {
                    sans_fermeture[rang] = true;
                    texte.ajouter(signe, &marque);
                }
            } else {
                texte.ajouter(signe, &marque);
            }
        } else {
            texte.ajouter(&reste[..pris], &marque);
        }
        precedent = source[i..i + pris].chars().next_back();
        i += pris;
    }
    texte
}

/// Y a-t-il plus loin un signe qui puisse fermer le style ouvert ?
fn ferme(suite: &str, signe: &str) -> bool {
    suite.match_indices(signe).any(|(j, _)| {
        // La suite d'étoiles qui contient ce signe : deux pile, c'est du gras et non `*`.
        let debut = if signe == "*" { suite[..j].trim_end_matches('*').len() } else { j };
        let double = signe == "*"
            && suite[debut..].len() - suite[debut..].trim_start_matches('*').len() == 2;
        let avant = suite[..debut].chars().next_back();
        let apres = suite[j + signe.len()..].chars().next();
        avant.is_some_and(|c| !c.is_whitespace())
            && !double
            && !(signe == "_" && apres.is_some_and(char::is_alphanumeric))
    })
}

/// La mention au début de `reste` et le nombre d'octets qu'elle occupe.
fn mention(reste: &str) -> Option<(Mention, usize)> {
    for (balise, qui) in [("<@tous>", Mention::Tous), ("<@ici>", Mention::Ici)] {
        if reste.starts_with(balise) {
            return Some((qui, balise.len()));
        }
    }
    let chiffres = reste.strip_prefix("<@")?;
    let fin = chiffres.find(|c: char| !c.is_ascii_digit())?;
    if !chiffres[fin..].starts_with('>') {
        return None;
    }
    Some((Mention::Personne(IdUtilisateur(chiffres[..fin].parse().ok()?)), fin + 3))
}

/// `[libellé](adresse)`, seulement si l'adresse est sûre.
fn lien_nomme(reste: &str) -> Option<(&str, &str, usize)> {
    let fin_libelle = reste.find(']')?;
    let libelle = &reste[1..fin_libelle];
    let apres = reste[fin_libelle + 1..].strip_prefix('(')?;
    let url = &apres[..fin_adresse(apres)];
    let longueur = fin_libelle + 2 + url.len() + 1;
    (apres[url.len()..].starts_with(')') && !libelle.is_empty() && lien_sur(url))
        .then_some((libelle, url, longueur))
}

/// Où s'arrête une adresse : à un blanc, à `<`, ou à une parenthèse qu'elle n'a pas ouverte.
fn fin_adresse(texte: &str) -> usize {
    let mut ouvertes = 0usize;
    for (i, c) in texte.char_indices() {
        match c {
            '(' => ouvertes += 1,
            ')' if ouvertes > 0 => ouvertes -= 1,
            ')' | '<' => return i,
            c if c.is_whitespace() => return i,
            _ => {}
        }
    }
    texte.len()
}

/// Adresse écrite telle quelle, sans la ponctuation qui termine la phrase.
fn adresse(reste: &str) -> Option<&str> {
    let url = reste[..fin_adresse(reste)]
        .trim_end_matches(['.', ',', ';', ':', '!', '?', '"', '\'', '*', '_', '`', ']']);
    lien_sur(url).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lire(source: &str) -> Vec<Bloc> {
        analyser(source, |id| (id.0 == 7).then(|| "Alexis".into()))
    }

    /// Le paragraphe unique, et pour chaque marque le passage qu'elle couvre.
    fn passages(source: &str) -> (String, Vec<(String, Marque)>) {
        match lire(source).as_slice() {
            [Bloc::Paragraphe(t)] => (
                t.contenu.clone(),
                t.marques.iter().map(|(p, m)| (t.contenu[p.clone()].into(), m.clone())).collect(),
            ),
            autre => panic!("un seul paragraphe attendu : {autre:?}"),
        }
    }

    fn gras() -> Marque {
        Marque { gras: true, ..Default::default() }
    }

    fn italique() -> Marque {
        Marque { italique: true, ..Default::default() }
    }

    fn code() -> Marque {
        Marque { code: true, ..Default::default() }
    }

    fn lien(url: &str) -> Marque {
        Marque { lien: Some(url.into()), ..Default::default() }
    }

    #[test]
    fn styles_et_imbrication() {
        let (texte, marques) = passages("a **gras _et italique_** puis `**code**` et *un*");
        assert_eq!(texte, "a gras et italique puis **code** et un");
        assert_eq!(
            marques,
            [
                ("gras ".into(), gras()),
                ("et italique".into(), Marque { gras: true, ..italique() }),
                ("**code**".into(), code()),
                ("un".into(), italique()),
            ]
        );
        let (texte, marques) = passages("***tout***");
        assert_eq!(texte, "tout");
        assert_eq!(marques, [("tout".into(), Marque { gras: true, ..italique() })]);
    }

    #[test]
    fn ce_qui_n_est_pas_ferme_reste_tel_quel() {
        for source in [
            "**pas fermé",
            "un * seul",
            "a*",
            "_",
            "`pas fermé",
            "``",
            "[texte](pas/une/adresse",
            "[texte]",
            "<@12",
            "<@>",
            "nom_de_fichier_long",
            "2 * 3 * 4",
            "*a **b",
            "é*",
            "\\",
            "||pas fermé",
        ] {
            let (texte, marques) = passages(source);
            assert_eq!(texte, source, "{source:?}");
            assert!(marques.is_empty(), "{source:?} : {marques:?}");
        }
        assert_eq!(passages("\\*pas italique\\*").0, "*pas italique*");
        // Un bloc de code jamais fermé n'avale pas le message.
        assert_eq!(passages("```\nsuite").0, "```\nsuite");
    }

    #[test]
    fn aucun_html() {
        for source in ["<b>non</b>", "<script>alert(1)</script>", "<img src=x onerror=y>", "&amp;"]
        {
            let (texte, marques) = passages(source);
            assert_eq!(texte, source);
            assert!(marques.is_empty());
        }
    }

    #[test]
    fn seuls_http_et_https_s_ouvrent() {
        for refuse in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,x",
            "ftp://a.fr",
            "http://",
            "https:///x",
            "https://a.fr/\u{202e}gpj.exe",
            "https://a.fr/\n",
            " https://a.fr",
        ] {
            assert!(!lien_sur(refuse), "{refuse:?}");
        }
        let (texte, marques) = passages("[clique](javascript:alert(1))");
        assert_eq!(texte, "[clique](javascript:alert(1))");
        assert!(marques.is_empty());

        let (texte, marques) =
            passages("voir [la page](https://a.fr/x_(y)), ou HTTPS://b.fr/a_b. (http://c.fr)");
        assert_eq!(texte, "voir la page, ou HTTPS://b.fr/a_b. (http://c.fr)");
        assert_eq!(
            marques,
            [
                ("la page".into(), lien("https://a.fr/x_(y)")),
                ("HTTPS://b.fr/a_b".into(), lien("HTTPS://b.fr/a_b")),
                ("http://c.fr".into(), lien("http://c.fr")),
            ]
        );
    }

    #[test]
    fn mentions() {
        let (texte, marques) = passages("<@7> et <@8>, pas `<@7>`");
        assert_eq!(texte, "\u{2009}@Alexis\u{2009} et \u{2009}@inconnu\u{2009}, pas <@7>");
        let personne = |id| Some(Mention::Personne(IdUtilisateur(id)));
        assert_eq!(marques[0].1.mention, personne(7));
        assert_eq!(marques[1].1.mention, personne(8));
        assert_eq!(marques[2].1, code());

        let (texte, marques) = passages("<@tous> ou <@ici>, pas <@nous>");
        assert_eq!(texte, "\u{2009}@tous\u{2009} ou \u{2009}@ici\u{2009}, pas <@nous>");
        assert_eq!(marques.len(), 2);
        assert_eq!(marques[0].1.mention, Some(Mention::Tous));
        assert_eq!(marques[1].1.mention, Some(Mention::Ici));
    }

    #[test]
    fn texte_masque() {
        let (texte, marques) = passages("fin : ||il **meurt**|| et a || b");
        assert_eq!(texte, "fin : il **meurt** et a || b");
        assert_eq!(
            marques,
            [("il **meurt**".into(), Marque { masque: true, ..Default::default() })]
        );
        assert_eq!(passages("||||").0, "||||");
    }

    #[test]
    fn blocs() {
        let blocs = lire("salut\n\n> cité\n> encore\n- un\n  12. deux\n```rs\n**x**\n\n```\nfin");
        let texte = |t: &str| Texte { contenu: t.into(), marques: Vec::new() };
        assert_eq!(
            blocs,
            [
                Bloc::Paragraphe(texte("salut")),
                Bloc::Citation(texte("cité\nencore")),
                Bloc::Element { niveau: 0, puce: "•".into(), texte: texte("un") },
                Bloc::Element { niveau: 1, puce: "12.".into(), texte: texte("deux") },
                Bloc::Code("**x**\n".into()),
                Bloc::Paragraphe(texte("fin")),
            ]
        );
        assert!(lire("").is_empty());
        assert!(lire("\n \n").is_empty());
    }

    #[test]
    fn quatre_mille_caracteres_hostiles() {
        for motif in
            ["*", "**a ", "_a ", "`", "[", "](", "> ", "- ", "<@", "http://", "```\n", "\\", "||a"]
        {
            let source: String = motif.chars().cycle().take(4000).collect();
            let debut = std::time::Instant::now();
            let blocs = lire(&source);
            assert!(debut.elapsed().as_secs() < 2, "{motif:?} : {:?}", debut.elapsed());
            assert!(blocs.len() <= 4000);
        }
        let long = "é".repeat(4000);
        assert_eq!(passages(&long).0.chars().count(), 4000);
        // Une longue suite de retraits ne creuse pas plus que le maximum.
        let retrait = format!("{}- x", " ".repeat(3990));
        assert!(matches!(lire(&retrait)[..], [Bloc::Element { niveau: 3, .. }]));
    }
}
