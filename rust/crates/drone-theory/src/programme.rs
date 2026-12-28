//! Programmes de l'EASA, révision de juin 2026. A1/A3 : AMC1 UAS.OPEN.020(4)(b) et
//! UAS.OPEN.040(3). A2 : AMC1 UAS.OPEN.030(2)(c).
use crate::{Bank, Date, Exam, Status};
use std::collections::BTreeSet;

const A1A3: [(&str, &str); 69] = [
    ("a1", "prudence et marchandises dangereuses"),
    ("a2", "commencer ou arrêter un vol"),
    ("a3i", "distances de sécurité"),
    ("a3ii", "rassemblements de personnes"),
    ("a3iii", "conduite face à un autre aéronef"),
    ("a3iv", "limite de hauteur"),
    ("a3v", "rôle de l'observateur"),
    ("a4i", "présence de tiers dans la zone"),
    ("a4ii", "informer les participants"),
    ("b1", "restrictions publiées, à jour"),
    ("b2", "zones géographiques et autorisations"),
    ("b3", "zones dans la géovigilance"),
    ("c1", "AESA et système européen"),
    ("c2i", "règlements applicables dans l'Union"),
    ("c2ii", "sous-catégories et classes"),
    ("c2iii", "enregistrement des exploitants"),
    ("c2iv", "responsabilités de l'exploitant"),
    ("c2v", "responsabilités du pilote"),
    ("c2vi", "compte rendu d'incident ou d'accident"),
    ("d1", "alcool, fatigue, maladie"),
    ("d2i", "ce qui limite la vue directe"),
    ("d2ii", "juger la distance d'un obstacle"),
    ("d2iii", "juger la vitesse"),
    ("d2iv", "juger la hauteur"),
    ("d2v", "attention et conscience de la situation"),
    ("d2vi", "vol de nuit"),
    ("e1i", "repérage de la zone"),
    ("e1ii", "lieu sûr pour s'exercer"),
    ("e1iii", "météo et environnement"),
    ("e1iv", "état du drone avant le vol"),
    ("e2i", "procédures normales"),
    ("e2ii", "position, hauteur et sens du drone"),
    ("e2iii", "surveiller le ciel"),
    ("e2iv", "danger pour les personnes et les biens"),
    ("e2va", "trajectoire en situation anormale"),
    ("e2vb", "positionnement dégradé"),
    ("e2vc", "personne qui entre dans la zone"),
    ("e2vd", "sortie de la zone prévue"),
    ("e2ve", "aéronef habité proche"),
    ("e2vf", "autre drone dans la zone"),
    ("e2vg", "perte de contrôle due à l'extérieur"),
    ("e2vh", "perte de liaison"),
    ("e3i", "entretien après le vol"),
    ("e3ii", "noter ses vols"),
    ("f1", "principes du vol"),
    ("f2", "effet de l'environnement sur le drone"),
    ("f3i", "commande et contrôle"),
    ("f3ii", "fréquences"),
    ("f3iii", "modes automatiques et reprise en main"),
    ("f4i", "éléments du système"),
    ("f4ii", "limites du drone"),
    ("f4iii", "piloter dans chaque phase du vol"),
    ("f4iv", "fonctions de sécurité"),
    ("f4v", "réglage de la perte de liaison"),
    ("f4vi", "réglage de la hauteur maximale"),
    ("f4vii", "charger les zones"),
    ("f4viii", "charger le numéro d'exploitant"),
    ("f4ixA", "fixer la charge"),
    ("f4ixB", "blessures par les hélices"),
    ("f4ixC", "manipuler les batteries"),
    ("f4x", "consignes d'entretien"),
    ("g1", "risques pour la vie privée"),
    ("g2", "principes du RGPD"),
    ("h1", "responsabilité en cas d'accident"),
    ("h2", "assurance : règles européennes"),
    ("h3", "assurance : règles de chaque pays"),
    ("i1", "risque de malveillance"),
    ("i2", "sûreté : règles européennes"),
    ("i3", "sûreté : règles de chaque pays"),
];

/// La ligne (b)(2)(i) de l'AMC réunit trois sortes d'appareils : une entrée pour chacune.
const A2: [(&str, &str); 23] = [
    (
        "a1",
        "risques près des personnes ou avec un drone plus lourd",
    ),
    ("a2", "évaluer le risque au sol"),
    ("a3", "préparer un vol et les situations imprévues"),
    ("a4", "météo et performances du drone"),
    ("b1iA", "vent, effets de la ville, turbulence"),
    ("b1iB", "température"),
    ("b1iC", "visibilité"),
    ("b1iD", "densité de l'air"),
    ("b1ii", "obtenir une prévision"),
    ("b2i-rotor", "domaine de vol : voilure tournante"),
    ("b2i-fixe", "domaine de vol : aile fixe"),
    ("b2i-hybride", "domaine de vol : hybride"),
    ("b2iiA", "équilibre avec nacelle ou charge"),
    ("b2iiB", "charges différentes et stabilité"),
    ("b2iiC", "centre de gravité de chaque modèle"),
    ("b2iii", "fixer la charge"),
    ("b2ivA", "énergie et situations dangereuses"),
    ("b2ivB", "types de batteries"),
    ("b2ivC", "vocabulaire des batteries"),
    ("b2ivD", "charge, usage, danger, rangement"),
    ("b3i", "mode basse vitesse"),
    ("b3ii", "évaluer la distance aux personnes"),
    ("b3iii", "règle 1 pour 1"),
];

/// Chaque ligne : son repère dans l'AMC, sans parenthèses, et son sujet résumé.
pub fn programme(exam: Exam) -> &'static [(&'static str, &'static str)] {
    match exam {
        Exam::A1A3 => &A1A3,
        Exam::A2 => &A2,
    }
}

impl Bank {
    /// Lignes du programme sans aucune question en service et à jour.
    pub fn uncovered(&self, today: Date) -> Vec<(&'static str, &'static str)> {
        let used = self.questions().iter();
        let used = used.filter(|q| q.meta.status != Status::Withdrawn && !q.meta.expired(today));
        let covered: BTreeSet<_> = used.flat_map(|q| &q.covers).map(String::as_str).collect();
        let lines = programme(self.exam()).iter().copied();
        lines.filter(|(c, _)| !covered.contains(c)).collect()
    }
}
