//! Fiches et questions : lecture et contrôle.
use crate::{Date, programme};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use toml::{Table, Value};

const SHEET_WORDS: usize = 300;

/// Élément refusé et raison.
#[derive(Debug, PartialEq)]
pub struct ContentError(pub(crate) String);

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ContentError {}

/// Les deux examens de la catégorie ouverte ; le second donne le BAPD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Exam {
    A1A3,
    A2,
}

impl Exam {
    /// Matières : UAS.OPEN.020(4)(b) pour A1/A3, UAS.OPEN.030(2)(c) pour A2.
    pub fn topics(self) -> &'static [Topic] {
        let (a1a3, a2) = Topic::ALL.split_at(9);
        match self {
            Self::A1A3 => a1a3,
            Self::A2 => a2,
        }
    }
}

/// Matières des deux examens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Topic {
    Securite,
    EspaceAerien,
    Reglementation,
    LimitesHumaines,
    Procedures,
    ConnaissanceDrone,
    ViePrivee,
    Assurance,
    Surete,
    Meteorologie,
    Performances,
    RisqueSol,
}

impl Topic {
    /// Les neuf de l'A1/A3, puis les trois de l'A2.
    pub const ALL: [Self; 12] = [
        Self::Securite,
        Self::EspaceAerien,
        Self::Reglementation,
        Self::LimitesHumaines,
        Self::Procedures,
        Self::ConnaissanceDrone,
        Self::ViePrivee,
        Self::Assurance,
        Self::Surete,
        Self::Meteorologie,
        Self::Performances,
        Self::RisqueSol,
    ];

    /// Nom dans les fichiers et dans la commande.
    pub fn name(self) -> &'static str {
        match self {
            Self::Securite => "securite",
            Self::EspaceAerien => "espace-aerien",
            Self::Reglementation => "reglementation",
            Self::LimitesHumaines => "limites-humaines",
            Self::Procedures => "procedures",
            Self::ConnaissanceDrone => "connaissance-drone",
            Self::ViePrivee => "vie-privee",
            Self::Assurance => "assurance",
            Self::Surete => "surete",
            Self::Meteorologie => "meteorologie",
            Self::Performances => "performances",
            Self::RisqueSol => "risque-sol",
        }
    }
}

/// `Ue` si la règle est commune à l'Union.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Country {
    Fr,
    Ue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Non relu par un professionnel.
    Draft,
    Valid,
    /// N'est plus posée.
    Withdrawn,
}

/// Champs communs aux fiches et aux questions.
#[derive(Clone, Debug, Deserialize)]
pub struct Meta {
    pub id: String,
    pub version: u32,
    pub exam: Exam,
    pub topic: Topic,
    pub country: Country,
    pub source_title: String,
    pub source_url: String,
    pub source_edition: String,
    pub source_date: Date,
    pub checked_on: Date,
    /// Dernier jour de validité.
    pub expires_on: Date,
    pub author: String,
    pub license: String,
    pub status: Status,
}

const META: [&str; 14] = [
    "id",
    "version",
    "exam",
    "topic",
    "country",
    "source_title",
    "source_url",
    "source_edition",
    "source_date",
    "checked_on",
    "expires_on",
    "author",
    "license",
    "status",
];

impl Meta {
    /// Règle à vérifier : elle a pu changer.
    pub fn expired(&self, today: Date) -> bool {
        today > self.expires_on
    }
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub meta: Meta,
    pub title: String,
    pub text: String,
}

/// `Reserve` : gardée pour un examen blanc, jamais montrée avant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pool {
    #[default]
    Revision,
    Reserve,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub meta: Meta,
    /// Ligne du programme couverte.
    pub objective: String,
    /// Lignes du programme officiel, par leur repère dans `programme`.
    pub covers: Vec<String>,
    /// Variantes d'une même question : jamais deux dans un examen.
    pub family: Option<String>,
    pub pool: Pool,
    pub text: String,
    pub choices: Vec<String>,
    /// Rang de la bonne réponse, à partir de 0.
    pub answer: usize,
    pub explanation: String,
    /// Une raison par choix, vide pour la bonne réponse.
    pub why_wrong: Vec<String>,
}

/// « s'il » et « s'ils » comptent comme « si ».
const ABSOLUTE: [&str; 9] = [
    "toujours",
    "jamais",
    "sauf",
    "seulement",
    "uniquement",
    "aucun",
    "aucune",
    "rien",
    "si",
];

fn words(text: &str) -> impl Iterator<Item = String> {
    let all = text.split(|x: char| !x.is_alphanumeric());
    all.filter(|w| !w.is_empty()).map(str::to_lowercase)
}

impl Question {
    /// Nom commun aux variantes ; une question seule a son identifiant.
    pub fn family(&self) -> &str {
        self.family.as_deref().unwrap_or(&self.meta.id)
    }

    /// De combien, en pour cent, la bonne réponse dépasse le plus long des autres choix. Rien si
    /// elle n'est pas la seule plus longue. Trop fréquent, cela permet de deviner.
    pub fn longest_by(&self) -> Option<usize> {
        let length = |c: &String| c.chars().count();
        let right = length(&self.choices[self.answer]);
        let others = self.choices.iter().enumerate();
        let others = others.filter(|(i, _)| *i != self.answer);
        let other = others.map(|(_, c)| length(c)).max()?;
        (right > other).then(|| (right - other) * 100 / other)
    }

    /// Deux choix commencent par le même mot et un autre non : la bonne réponse est-elle à
    /// l'écart ? Trop fréquent, cela permet de deviner. Rien si les débuts n'opposent personne.
    pub fn stands_alone(&self) -> Option<bool> {
        let starts = self.starts();
        let same = |s: &String| starts.iter().filter(|o| *o == s).count();
        let alone = starts.iter().filter(|s| same(s) == 1).count();
        (0 < alone && alone < starts.len()).then(|| same(&starts[self.answer]) == 1)
    }

    /// Premier mot de chaque choix.
    fn starts(&self) -> Vec<String> {
        let start = |c: &String| words(c).next().unwrap_or_default();
        self.choices.iter().map(start).collect()
    }

    /// La bonne réponse commence-t-elle par « non » ? Rien si les choix n'opposent pas oui et non.
    pub fn says_no(&self) -> Option<bool> {
        let starts = self.starts();
        let has = |w: &str| starts.iter().any(|s| s == w);
        (has("oui") && has("non")).then(|| starts[self.answer] == "non")
    }

    /// Choix qui contiennent un mot absolu ou une condition : combien, et la bonne réponse en
    /// est-elle ? Jamais bons, ou presque toujours, ils permettent de deviner.
    pub fn absolutes(&self) -> (usize, bool) {
        let marked = |c: &String| {
            let all: Vec<_> = words(c).collect();
            let if_he = |w: &[String]| w[0] == "s" && (w[1] == "il" || w[1] == "ils");
            all.iter().any(|w| ABSOLUTE.contains(&w.as_str())) || all.windows(2).any(if_he)
        };
        let count = self.choices.iter().filter(|c| marked(c)).count();
        (count, marked(&self.choices[self.answer]))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    #[serde(default)]
    sheet: Vec<Table>,
    #[serde(default)]
    question: Vec<Table>,
    #[serde(default)]
    passage: Vec<Passage>,
}

/// Où relire ce qu'une famille de questions demande.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Passage {
    /// Une question sans famille donne son identifiant.
    family: String,
    sheet: String,
    /// Première ligne du paragraphe ; absente, le premier de la fiche.
    heading: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetBody {
    title: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionBody {
    objective: String,
    #[serde(default)]
    covers: Vec<String>,
    family: Option<String>,
    #[serde(default)]
    pool: Pool,
    text: String,
    choices: Vec<String>,
    answer: usize,
    explanation: String,
    why_wrong: Vec<String>,
}

/// Contenu contrôlé d'un examen : au moins une fiche par thème, et des questions.
#[derive(Clone, Debug)]
pub struct Bank {
    exam: Exam,
    sheets: Vec<Sheet>,
    questions: Vec<Question>,
    /// Par famille : le rang de la fiche et le paragraphe.
    passages: BTreeMap<String, (usize, String)>,
}

impl Bank {
    /// Lit des couples nom de fichier, texte TOML.
    pub fn from_toml<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, ContentError> {
        let (mut sheets, mut questions) = (Vec::new(), Vec::new());
        let mut links = Vec::new();
        let mut ids = BTreeSet::new();
        for (name, text) in files {
            let refuse = |what: &str| ContentError(format!("{name} : {what}"));
            let file: File = toml::from_str(text).map_err(|e| refuse(&e.to_string()))?;
            if file.schema != 1 {
                return Err(refuse("schema : 1 attendu"));
            }
            links.extend(file.passage);
            let sheet = file.sheet.into_iter().map(|t| (true, t));
            for (is_sheet, table) in sheet.chain(file.question.into_iter().map(|t| (false, t))) {
                let id = table.get("id").and_then(Value::as_str).unwrap_or("sans id");
                let id = id.to_owned();
                let refuse = |what: String| refuse(&format!("{id} : {what}"));
                if is_sheet {
                    sheets.push(sheet_from(table).map_err(refuse)?);
                } else {
                    questions.push(question_from(table).map_err(refuse)?);
                }
                if !ids.insert(id.clone()) {
                    return Err(refuse("identifiant déjà pris".into()));
                }
            }
        }
        let metas = sheets.iter().map(|s: &Sheet| &s.meta);
        let mut metas = metas.chain(questions.iter().map(|q: &Question| &q.meta));
        let exam = metas.next().map(|m| m.exam);
        let exam = exam.ok_or(ContentError("aucune fiche, aucune question".into()))?;
        if let Some(m) = metas.find(|m| m.exam != exam) {
            let what = format!("{} : deux examens dans le même dossier", m.id);
            return Err(ContentError(what));
        }
        for &t in exam.topics() {
            if !sheets.iter().any(|s: &Sheet| s.meta.topic == t) {
                let what = format!("thème {} : aucune fiche", t.name());
                return Err(ContentError(what));
            }
        }
        // Le tirage écarte les variantes thème par thème.
        let mut families = BTreeMap::new();
        for q in &questions {
            let Some(family) = &q.family else { continue };
            if *families.entry(family).or_insert(q.meta.topic) != q.meta.topic {
                let what = format!("{} : famille {family} dans deux thèmes", q.meta.id);
                return Err(ContentError(what));
            }
        }
        let mut passages = BTreeMap::new();
        for p in links {
            let refuse = |what| ContentError(format!("passage de {} : {what}", p.family));
            let mut asked = questions.iter().filter(|q| q.family() == p.family);
            let asked = asked.next().ok_or_else(|| refuse("aucune question"))?;
            let place = |s: &Sheet| s.meta.id == p.sheet && s.meta.topic == asked.meta.topic;
            let sheet = sheets.iter().position(place);
            let sheet = sheet.ok_or_else(|| refuse("fiche absente de ce thème"))?;
            let mut blocks = sheets[sheet].text.trim().split("\n\n");
            let block = match &p.heading {
                Some(h) => blocks.find(|b| b.lines().next() == Some(h)),
                None => blocks.next(),
            };
            let block = block.ok_or_else(|| refuse("titre absent de la fiche"))?;
            if passages
                .insert(p.family.clone(), (sheet, block.to_owned()))
                .is_some()
            {
                return Err(refuse("donné deux fois"));
            }
        }
        Ok(Self {
            exam,
            sheets,
            questions,
            passages,
        })
    }

    /// La fiche et le paragraphe à relire après une erreur à cette question.
    pub fn passage(&self, q: &Question) -> Option<(&Sheet, &str)> {
        let (sheet, text) = self.passages.get(q.family())?;
        Some((&self.sheets[*sheet], text))
    }

    pub fn exam(&self) -> Exam {
        self.exam
    }

    /// Dans l'ordre des fichiers ; au moins une pour un thème de cet examen.
    pub fn sheets(&self, topic: Topic) -> impl Iterator<Item = &Sheet> {
        self.sheets.iter().filter(move |s| s.meta.topic == topic)
    }

    pub fn questions(&self) -> &[Question] {
        &self.questions
    }

    /// Fiches et questions encore en service.
    pub fn in_use(&self) -> impl Iterator<Item = &Meta> {
        let sheets = self.sheets.iter().map(|s| &s.meta);
        let all = sheets.chain(self.questions.iter().map(|q| &q.meta));
        all.filter(|m| m.status != Status::Withdrawn)
    }
}

/// Sépare les champs communs, pour refuser tout champ inconnu dans le reste.
fn split<T: DeserializeOwned>(mut table: Table) -> Result<(Meta, T), String> {
    let mut common = Table::new();
    for key in META {
        let value = match table.remove(key) {
            Some(Value::Datetime(d)) => Value::String(d.to_string()),
            Some(v) => v,
            None => return Err(format!("{key} : absent")),
        };
        common.insert(key.into(), value);
    }
    let meta: Meta = common.try_into().map_err(|e| format!("{e}"))?;
    let body = table.try_into().map_err(|e| format!("{e}"))?;
    check_meta(&meta)?;
    Ok((meta, body))
}

fn check_meta(m: &Meta) -> Result<(), String> {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if !(1..=64).contains(&m.id.len()) || !m.id.bytes().all(allowed) {
        return Err("id : 1 à 64 minuscules sans accent, chiffres ou -".into());
    }
    if !["https://", "http://"]
        .iter()
        .any(|p| m.source_url.starts_with(p))
    {
        return Err("source_url : adresse http attendue".into());
    }
    if !m.exam.topics().contains(&m.topic) {
        return Err("topic : absent de cet examen".into());
    }
    plain("source_url", &m.source_url)?;
    plain("source_title", &m.source_title)?;
    plain("source_edition", &m.source_edition)?;
    plain("author", &m.author)?;
    plain("license", &m.license)?;
    if m.checked_on < m.source_date {
        return Err("checked_on : avant source_date".into());
    }
    if m.expires_on < m.checked_on || m.expires_on > m.checked_on.plus_six_months() {
        return Err("expires_on : dans les six mois après checked_on".into());
    }
    Ok(())
}

/// Texte présent, sans caractère de commande : il pourrait piloter le terminal.
fn plain(name: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("{name} : vide"));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(format!("{name} : caractère de commande"));
    }
    Ok(())
}

fn sheet_from(table: Table) -> Result<Sheet, String> {
    let (meta, SheetBody { title, text }) = split(table)?;
    plain("title", &title)?;
    plain("text", &text)?;
    let words = text.split_whitespace().count();
    if words > SHEET_WORDS {
        return Err(format!("text : {words} mots, {SHEET_WORDS} au plus"));
    }
    if ["![", "`", "<"].iter().any(|bad| text.contains(bad)) {
        return Err("text : ni image, ni code, ni balise".into());
    }
    Ok(Sheet { meta, title, text })
}

fn question_from(table: Table) -> Result<Question, String> {
    let (meta, b) = split::<QuestionBody>(table)?;
    if b.pool == Pool::Reserve && meta.exam != Exam::A2 {
        return Err("pool : pas de réserve en A1/A3".into());
    }
    let known = |c: &String| programme(meta.exam).iter().any(|(p, _)| p == c);
    if let Some(c) = b.covers.iter().find(|c| !known(c)) {
        return Err(format!("covers : {c:?} absent du programme"));
    }
    if let Some(f) = &b.family {
        plain("family", f)?;
    }
    plain("objective", &b.objective)?;
    plain("text", &b.text)?;
    plain("explanation", &b.explanation)?;
    if !(3..=4).contains(&b.choices.len()) || b.why_wrong.len() != b.choices.len() {
        return Err("choices : 3 ou 4, avec autant de why_wrong".into());
    }
    if b.choices.iter().collect::<BTreeSet<_>>().len() != b.choices.len() {
        return Err("choices : deux fois le même".into());
    }
    if b.answer >= b.choices.len() {
        return Err("answer : hors de la liste".into());
    }
    for (i, (choice, why)) in b.choices.iter().zip(&b.why_wrong).enumerate() {
        plain("choices", choice)?;
        if i != b.answer {
            plain("why_wrong", why)?;
        } else if !why.is_empty() {
            return Err("why_wrong : vide pour la bonne réponse".into());
        }
    }
    Ok(Question {
        meta,
        objective: b.objective,
        covers: b.covers,
        family: b.family,
        pool: b.pool,
        text: b.text,
        choices: b.choices,
        answer: b.answer,
        explanation: b.explanation,
        why_wrong: b.why_wrong,
    })
}
