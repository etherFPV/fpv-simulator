//! Image en couleurs : traits, disques et texte.

pub type Color = [u8; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Trois octets par point, ligne par ligne depuis le haut.
    pub rgb: Vec<u8>,
}

/// Largeur et hauteur d'une lettre, espace compris.
pub const LETTER: [i64; 2] = [6, 8];

impl Image {
    pub fn new(width: usize, height: usize, color: Color) -> Self {
        Self {
            width,
            height,
            rgb: color.repeat(width * height),
        }
    }

    pub fn put(&mut self, x: i64, y: i64, color: Color) {
        if (0..self.width as i64).contains(&x) && (0..self.height as i64).contains(&y) {
            let at = 3 * (y as usize * self.width + x as usize);
            self.rgb[at..at + 3].copy_from_slice(&color);
        }
    }

    pub fn fill(&mut self, [x, y]: [i64; 2], [w, h]: [i64; 2], color: Color) {
        for b in y..y + h {
            for a in x..x + w {
                self.put(a, b, color);
            }
        }
    }

    pub fn disc(&mut self, [x, y]: [f64; 2], radius: f64, color: Color) {
        let r = radius.ceil() as i64;
        let (cx, cy) = (x.round() as i64, y.round() as i64);
        for b in -r..=r {
            for a in -r..=r {
                if ((a * a + b * b) as f64) <= radius * radius {
                    self.put(cx + a, cy + b, color);
                }
            }
        }
    }

    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], radius: f64, color: Color) {
        let gap = [b[0] - a[0], b[1] - a[1]];
        let steps = gap[0].abs().max(gap[1].abs()).ceil();
        // Un trait hors de l'image ne coûte rien.
        let limit = 4.0 * (self.width + self.height) as f64;
        if !(0.0..=limit).contains(&steps) {
            return;
        }
        for k in 0..=steps as u32 {
            let t = f64::from(k) / steps.max(1.0);
            self.disc([a[0] + t * gap[0], a[1] + t * gap[1]], radius, color);
        }
    }

    pub fn text(&mut self, [x, y]: [i64; 2], text: &str, color: Color) {
        for (k, c) in text.chars().enumerate() {
            let left = x + k as i64 * LETTER[0];
            for (row, bits) in (y..).zip(glyph(c)) {
                for column in 0..5 {
                    if bits >> (4 - column) & 1 == 1 {
                        self.put(left + column, row, color);
                    }
                }
            }
        }
    }

    /// Texte sur un fond, lisible partout.
    pub fn label(&mut self, [x, y]: [i64; 2], text: &str, color: Color, back: Color) {
        let width = text.chars().count() as i64 * LETTER[0];
        self.fill([x - 2, y - 2], [width + 3, LETTER[1] + 3], back);
        self.text([x, y], text, color);
    }

    pub fn paste(&mut self, other: &Self, [x, y]: [usize; 2]) {
        for row in 0..other.height.min(self.height.saturating_sub(y)) {
            let from = 3 * row * other.width;
            let to = 3 * ((y + row) * self.width + x);
            let bytes = 3 * other.width.min(self.width - x);
            self.rgb[to..to + bytes].copy_from_slice(&other.rgb[from..from + bytes]);
        }
    }
}

/// Capitales seulement, sans accent : cinq points sur sept, une ligne par nombre.
fn glyph(c: char) -> [u8; 7] {
    let plain = match c.to_uppercase().next().unwrap_or(c) {
        'À' | 'Â' => 'A',
        'Ç' => 'C',
        'É' | 'È' | 'Ê' => 'E',
        'Î' | 'Ï' => 'I',
        'Ô' => 'O',
        'Ù' | 'Û' => 'U',
        c => c,
    };
    match plain {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 6, 8, 16, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ' ' => [0; 7],
        '-' => [0, 0, 0, 14, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        ';' => [0, 12, 12, 0, 12, 4, 8],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '\'' | '’' => [4, 4, 8, 0, 0, 0, 0],
        '°' => [6, 9, 9, 6, 0, 0, 0],
        '@' => [14, 17, 23, 21, 23, 16, 14],
        // Un signe absent se voit.
        _ => [31, 17, 17, 17, 17, 17, 31],
    }
}
