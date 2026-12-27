//! Jour du calendrier, sans heure.
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Nombre de jours depuis le 01/01/1970.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date(i64);

impl Date {
    pub fn from_unix_seconds(s: u64) -> Self {
        Self((s / 86_400) as i64)
    }

    pub fn plus_days(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// Même jour six mois plus tard, ou dernier jour du mois s'il est plus court.
    pub(crate) fn plus_six_months(self) -> Self {
        let (y, m, d) = self.civil();
        let (y, m) = if m > 6 { (y + 1, m - 6) } else { (y, m + 6) };
        let last = (28..=d).rev().find(|&d| Self::new(y, m, d).is_some());
        Self::new(y, m, last.unwrap_or(d)).expect("jour contrôlé")
    }

    pub fn french(self) -> String {
        let (y, m, d) = self.civil();
        format!("{d:02}/{m:02}/{y}")
    }

    fn new(y: i64, m: i64, d: i64) -> Option<Self> {
        // Année commencée en mars : le jour ajouté des années bissextiles tombe à la fin.
        let (yy, mm) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
        let days = 365 * yy + yy / 4 - yy / 100 + yy / 400 + (153 * mm + 2) / 5 + d - 1;
        let date = Self(days - 719_468);
        ((1970..=9999).contains(&y) && date.civil() == (y, m, d)).then_some(date)
    }

    fn civil(self) -> (i64, i64, i64) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let (d, m) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
        (yoe + era * 400 + i64::from(m <= 2), m, d)
    }
}

impl FromStr for Date {
    type Err = String;

    /// `AAAA-MM-JJ`, rien d'autre.
    fn from_str(s: &str) -> Result<Self, String> {
        let parts: Option<Vec<i64>> = s.split('-').map(|p| p.parse().ok()).collect();
        let date = match parts.as_deref() {
            Some(&[y, m, d]) if (1..=12).contains(&m) && (1..=31).contains(&d) => {
                Self::new(y, m, d)
            }
            _ => None,
        };
        date.filter(|d| d.to_string() == s)
            .ok_or_else(|| format!("{s:?} : jour AAAA-MM-JJ attendu"))
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.civil();
        write!(f, "{y:04}-{m:02}-{d:02}")
    }
}

impl TryFrom<String> for Date {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

impl From<Date> for String {
    fn from(d: Date) -> Self {
        d.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Date;

    /// Tous les jours de 1970 à 2100, comptés à la main.
    #[test]
    fn every_day_is_counted_once() {
        let mut n = 0;
        for y in 1970..=2100 {
            let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
            let feb = if leap { 29 } else { 28 };
            for (m, days) in (1..).zip([31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]) {
                for d in 1..=days {
                    assert_eq!(Date::new(y, m, d), Some(Date(n)));
                    n += 1;
                }
                assert_eq!(Date::new(y, m, days + 1), None);
            }
        }
    }
}
