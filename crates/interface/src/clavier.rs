//! Parcourt chaque scène au clavier, sans fenêtre : tout ce qui se clique s'atteint par Tab, et
//! tout ce qui s'atteint a un nom.

use std::{collections::BTreeSet, time::Duration};

use gpui_kit::{
    Modifiers, TestAppContext, VisualTestContext, base::Root, point, prelude::*, px, size,
};
use serde_json::Value;

use crate::{application::Application, ecrans};

fn arbre(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    let json = cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json()
    });
    serde_json::from_str(&json.unwrap()).unwrap()
}

/// Rôle, nom, et d'où vient l'élément.
fn decrire(arbre: &Value, cle: &str) -> (String, String, String) {
    let noeud = &arbre["nodes"][cle];
    let texte = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let aria = &noeud["aria"];
    let mut nom = texte(&aria["label"]);
    if nom.is_empty() {
        // Un lecteur d'écran compose le nom avec le texte qui est dedans.
        for enfant in noeud["children"].as_array().into_iter().flatten() {
            let (role, dedans, _) = decrire(arbre, enfant.as_str().unwrap());
            nom += &dedans;
            if role == "Label" {
                nom += &texte(&arbre["nodes"][enfant.as_str().unwrap()]["aria"]["value"]);
            }
        }
    }
    let origine = format!("{} {}", texte(&noeud["element_id"]), texte(&noeud["source_location"]));
    (texte(&aria["role"]), nom, origine)
}

#[gpui_kit::test]
#[ignore = "plusieurs minutes ; SCENE=01-chat pour une seule"]
fn tout_au_clavier(cx: &mut TestAppContext) {
    cx.update(|cx| crate::initialiser(cx).unwrap());
    let filtre = std::env::var("SCENE").unwrap_or_default();
    let mut defauts = BTreeSet::new();
    for scene in ecrans::scenes() {
        if scene.clair || !scene.nom.starts_with(&filtre) {
            continue;
        }
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            vue.read(cx).etat.clone().update(cx, scene.preparer);
            Root::new(vue, window, cx)
        });
        cx.simulate_resize(size(px(1440.), px(900.)));
        cx.simulate_accessibility_activation();
        for _ in 0..5 {
            arbre(cx);
            cx.executor().advance_clock(Duration::from_millis(100));
        }
        for (x, y) in scene.clics {
            cx.simulate_click(point(px(*x), px(*y)), Modifiers::none());
            arbre(cx);
        }
        let mut vus: Vec<String> = Vec::new();
        for tour in 0..300 {
            cx.update(|window, cx| window.focus_next(cx));
            let a = arbre(cx);
            let Some(cle) = a["gpui_focus"].as_str() else {
                defauts.insert(format!("{} : arrêt {tour} sans rôle", scene.nom));
                continue;
            };
            let id = a["nodes"][cle]["accesskit_id"].as_str().unwrap().to_string();
            if vus.contains(&id) {
                break;
            }
            vus.push(id);
            let (role, nom, origine) = decrire(&a, cle);
            if nom.is_empty() {
                defauts.insert(format!("{} : sans nom, {role} {origine}", scene.nom));
            }
        }
        let a = arbre(cx);
        for (cle, noeud) in a["nodes"].as_object().unwrap() {
            // Les boutons de la fenêtre restent à la souris, comme partout : le clavier a ceux du système.
            if ["Agrandir", "Réduire", "Fermer"]
                .iter()
                .any(|n| noeud["element_id"] == format!("Name(\"{n}\")"))
            {
                continue;
            }
            // Un seul arrêt par groupe, puis les flèches ; c'est le groupe qui doit s'atteindre.
            let role = noeud["aria"]["role"].as_str().unwrap_or_default();
            if matches!(role, "RadioButton" | "ListBoxOption") {
                continue;
            }
            if role == "RadioGroup"
                && !noeud["children"].as_array().into_iter().flatten().any(|enfant| {
                    let id = &a["nodes"][enfant.as_str().unwrap()]["accesskit_id"];
                    vus.iter().any(|vu| id == vu)
                })
            {
                defauts.insert(format!("{} : groupe hors de Tab, {cle}", scene.nom));
            }
            let actions = noeud["aria"]["on_action"].to_string();
            let (role, nom, origine) = decrire(&a, cle);
            if actions.contains("Click")
                && !vus.contains(&noeud["accesskit_id"].as_str().unwrap().to_string())
            {
                defauts.insert(format!("{} : hors de Tab, {role} « {nom} » {origine}", scene.nom));
            }
        }
        println!("{} : {} arrêts", scene.nom, vus.len());
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    assert!(defauts.is_empty(), "{:#?}", defauts);
}
