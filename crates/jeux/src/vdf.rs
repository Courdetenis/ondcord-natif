//! Le format texte de Steam : `"clé" "valeur"` et `"clé" { … }`.

/// Au-delà, le fichier est abîmé.
const PROFONDEUR: usize = 16;

#[derive(Debug, PartialEq)]
pub enum Valeur {
    Texte(String),
    Bloc(Bloc),
}

/// Les noms de clés gardent leur casse, mais se cherchent sans elle, comme le fait Steam.
#[derive(Debug, Default, PartialEq)]
pub struct Bloc(pub Vec<(String, Valeur)>);

impl Bloc {
    pub fn texte(&self, cle: &str) -> Option<&str> {
        self.0.iter().find_map(|(c, v)| match v {
            Valeur::Texte(t) if c.eq_ignore_ascii_case(cle) => Some(t.as_str()),
            _ => None,
        })
    }

    pub fn bloc(&self, cle: &str) -> Option<&Bloc> {
        self.0.iter().find_map(|(c, v)| match v {
            Valeur::Bloc(b) if c.eq_ignore_ascii_case(cle) => Some(b),
            _ => None,
        })
    }
}

enum Signe {
    Mot(String),
    Ouvre,
    Ferme,
}

fn suivant(reste: &mut std::iter::Peekable<std::str::Chars>) -> Option<Signe> {
    loop {
        match reste.next()? {
            '{' => return Some(Signe::Ouvre),
            '}' => return Some(Signe::Ferme),
            '"' => break,
            '/' if reste.peek() == Some(&'/') => while reste.next()? != '\n' {},
            _ => {}
        }
    }
    let mut mot = String::new();
    loop {
        // Un mot jamais refermé : le fichier est coupé, on garde ce qui précède.
        match reste.next()? {
            '"' => return Some(Signe::Mot(mot)),
            '\\' => mot.push(match reste.next()? {
                'n' => '\n',
                't' => '\t',
                autre => autre,
            }),
            autre => mot.push(autre),
        }
    }
}

fn bloc(reste: &mut std::iter::Peekable<std::str::Chars>, profondeur: usize) -> Bloc {
    let mut lu = Bloc::default();
    while let Some(Signe::Mot(cle)) = suivant(reste) {
        match suivant(reste) {
            Some(Signe::Mot(texte)) => lu.0.push((cle, Valeur::Texte(texte))),
            Some(Signe::Ouvre) if profondeur < PROFONDEUR => {
                lu.0.push((cle, Valeur::Bloc(bloc(reste, profondeur + 1))));
            }
            _ => break,
        }
    }
    lu
}

/// Ce qui se lit d'un fichier abîmé ou coupé, jamais une erreur.
pub fn lire(texte: &str) -> Bloc {
    bloc(&mut texte.chars().peekable(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entier_coupe_ou_abime() {
        let lu = lire(
            "// note\n\"A\" { \"b\" \"C:\\\\Jeux \\\"x\\\"\" \"c\" { \"d\" \"1\" } \"e\" \"2\" }",
        );
        let a = lu.bloc("a").unwrap();
        assert_eq!(a.texte("B"), Some("C:\\Jeux \"x\""));
        assert_eq!(a.bloc("c").unwrap().texte("d"), Some("1"));
        assert_eq!(a.texte("e"), Some("2"));
        assert_eq!(lire("\"A\" { \"b\" \"1\" \"c").bloc("A").unwrap().texte("b"), Some("1"));
        for abime in ["", "}", "{", "\"", "\"a\"", "\"a\" }", "\u{0}\u{1}", "\"a\" \"\\"] {
            lire(abime);
        }
        lire(&"\"a\" {".repeat(100_000));
    }
}
