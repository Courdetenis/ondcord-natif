//! Horodatages du serveur, écrits dans le fuseau de l'ordinateur.

use jiff::{Timestamp, ToSpan as _, ZonedDateTime, tz::TimeZone};
use protocole::Horodatage;

const JOURS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn locale(quand: Horodatage) -> ZonedDateTime {
    Timestamp::from_millisecond(quand).unwrap_or_default().to_zoned_datetime(TimeZone::system())
}

pub(crate) fn maintenant() -> Horodatage {
    Timestamp::now().as_millisecond()
}

/// « 21:03 ».
pub(crate) fn heure(quand: Horodatage) -> String {
    let d = locale(quand);
    format!("{:02}:{:02}", d.hour(), d.minute())
}

/// « Aujourd'hui », « Hier », « lundi 3 mars », avec l'année si ce n'est pas celle-ci.
pub(crate) fn jour(quand: Horodatage) -> String {
    jour_vu_de(&locale(quand), &ZonedDateTime::now())
}

fn jour_vu_de(d: &ZonedDateTime, ici: &ZonedDateTime) -> String {
    if d.date() == ici.date() {
        return "Aujourd'hui".into();
    }
    if ici.date().checked_sub(1.day()).is_ok_and(|hier| hier == d.date()) {
        return "Hier".into();
    }
    let semaine = JOURS[d.weekday().to_monday_zero_offset() as usize];
    let mois = MOIS[d.month() as usize - 1];
    if d.year() == ici.year() {
        format!("{semaine} {} {mois}", d.day())
    } else {
        format!("{semaine} {} {mois} {}", d.day(), d.year())
    }
}

/// « 3 décembre », avec l'année si ce n'est pas celle-ci.
pub(crate) fn date(quand: Horodatage) -> String {
    let d = locale(quand);
    let mois = MOIS[d.month() as usize - 1];
    match d.year() == ZonedDateTime::now().year() {
        true => format!("{} {mois}", d.day()),
        false => format!("{} {mois} {}", d.day(), d.year()),
    }
}

/// « mars 2021 ».
pub(crate) fn mois(quand: Horodatage) -> String {
    let d = locale(quand);
    format!("{} {}", MOIS[d.month() as usize - 1], d.year())
}

/// Temps écoulé : « 48 min », « 1 h 12 ».
pub(crate) fn duree(depuis: Horodatage) -> String {
    match (maintenant() - depuis).max(0) / 60_000 {
        0 => "moins d'une minute".into(),
        m @ 1..60 => format!("{m} min"),
        m => format!("{} h {:02}", m / 60, m % 60),
    }
}

/// [`duree`] d'un jeu, à côté de son nom : « à l'instant », « 42 min ».
pub(crate) fn ecoule(depuis: Horodatage) -> String {
    match maintenant() - depuis < 60_000 {
        true => "à l'instant".into(),
        false => duree(depuis),
    }
}

/// « aujourd'hui », « hier », « lundi » cette semaine, puis « 3 décembre ».
pub(crate) fn recemment(quand: Horodatage) -> String {
    let (d, ici) = (locale(quand), ZonedDateTime::now());
    match ici.date().since(d.date()).map(|ecart| ecart.get_days()) {
        Ok(0) => "aujourd'hui".into(),
        Ok(1) => "hier".into(),
        Ok(2..7) => JOURS[d.weekday().to_monday_zero_offset() as usize].into(),
        _ => date(quand),
    }
}

/// Temps restant : « expire dans 3 jours ».
pub(crate) fn expiration(quand: Option<Horodatage>) -> String {
    let Some(quand) = quand else { return "n'expire pas".into() };
    let minutes = (quand - maintenant()).max(0) / 60_000;
    let (nombre, unite) = match minutes {
        0..60 => (minutes.max(1), "minute"),
        60..1440 => (minutes / 60, "heure"),
        _ => (minutes / 1440, "jour"),
    };
    format!("expire dans {nombre} {unite}{}", if nombre > 1 { "s" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jours_en_clair() {
        let ici: ZonedDateTime = "2026-03-02T00:30:00[Europe/Paris]".parse().unwrap();
        let dit = |d: &str| jour_vu_de(&d.parse().unwrap(), &ici);
        assert_eq!(dit("2026-03-02T00:01:00[Europe/Paris]"), "Aujourd'hui");
        assert_eq!(dit("2026-03-01T23:59:00[Europe/Paris]"), "Hier");
        assert_eq!(dit("2026-02-24T12:00:00[Europe/Paris]"), "mardi 24 février");
        assert_eq!(dit("2025-12-31T12:00:00[Europe/Paris]"), "mercredi 31 décembre 2025");
    }

    #[test]
    fn durees() {
        let il_y_a = |minutes: i64| duree(maintenant() - minutes * 60_000);
        assert_eq!(il_y_a(48), "48 min");
        assert_eq!(il_y_a(72), "1 h 12");
        assert_eq!(ecoule(maintenant() + 5000), "à l'instant");
        assert_eq!(ecoule(maintenant() - 185 * 60_000), "3 h 05");
        assert_eq!(recemment(maintenant()), "aujourd'hui");
        assert!(JOURS.contains(&recemment(maintenant() - 3 * 86_400_000).as_str()));
        assert!(!JOURS.contains(&recemment(maintenant() - 9 * 86_400_000).as_str()));
        assert_eq!(expiration(None), "n'expire pas");
        assert_eq!(expiration(Some(maintenant() + 3 * 86_400_000 + 60_000)), "expire dans 3 jours");
    }
}
