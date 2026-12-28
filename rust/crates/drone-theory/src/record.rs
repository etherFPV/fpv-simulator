//! Empreintes : un texte changé doit changer de version.
use crate::Bank;
use std::collections::BTreeMap;

impl Bank {
    /// Compare le contenu à l'ancien relevé, une ligne « identifiant version empreinte » par fiche
    /// et par question. Rend le nouveau relevé, ou les textes changés sans hausse de version.
    ///
    /// Un identifiant disparu reste au relevé : il ne revient pas avec un autre texte.
    pub fn record(&self, old: &str) -> Result<String, Vec<String>> {
        let line = |l: &str| {
            let mut parts = l.split(' ').map(str::to_owned);
            let (id, version, print) = (parts.next()?, parts.next()?, parts.next()?);
            Some((id, (version.parse::<u32>().ok()?, print)))
        };
        // Une ligne illisible ne doit pas faire oublier une version.
        let read = old.lines().map(|l| line(l).ok_or_else(|| l.to_owned()));
        let mut all: BTreeMap<_, _> = read.collect::<Result<_, _>>().map_err(|l| vec![l])?;
        let sheets = self.exam().topics().iter().flat_map(|&t| self.sheets(t));
        let sheets = sheets.map(|s| (&s.meta, format!("{:?}", (&s.title, &s.text))));
        let questions = self.questions().iter().map(|q| {
            let body = (&q.text, &q.choices, q.answer, &q.explanation, &q.why_wrong);
            (&q.meta, format!("{body:?}"))
        });
        let mut wrong = Vec::new();
        for (m, body) in sheets.chain(questions) {
            let print = blake3::hash(body.as_bytes()).to_hex()[..16].to_owned();
            let new = (m.version, print);
            if let Some(old) = all.insert(m.id.clone(), new.clone())
                && old != new
                && old.0 >= new.0
            {
                wrong.push(m.id.clone());
            }
        }
        if !wrong.is_empty() {
            return Err(wrong);
        }
        let lines = all.iter().map(|(id, (v, p))| format!("{id} {v} {p}\n"));
        Ok(lines.collect())
    }
}
