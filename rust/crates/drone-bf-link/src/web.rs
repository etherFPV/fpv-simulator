//! Ce qu'il faut de WebSocket (RFC 6455) pour le site officiel de Betaflight, et pour lui seul.

/// Seule page qui peut parler à Betaflight. Le navigateur écrit lui-même cette ligne : une autre page
/// ne peut pas la choisir.
const ORIGIN: &str = "https://app.betaflight.com";
/// Demande la plus longue. Celle de Chrome 159 fait environ 600 octets.
const LONGEST_REQUEST: usize = 8192;
/// Message le plus long. Betaflight lit des demandes de quelques centaines d'octets.
const LONGEST_FRAME: usize = 65536;

/// Réponse à la demande du navigateur, une fois ses en-têtes complets, et leur longueur.
/// `Ok(None)` : la suite manque. `Err` : à couper sans répondre.
pub fn welcome(request: &[u8]) -> Result<Option<(Vec<u8>, usize)>, ()> {
    let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
        return if request.len() < LONGEST_REQUEST {
            Ok(None)
        } else {
            Err(())
        };
    };
    let text = std::str::from_utf8(&request[..end]).map_err(|_| ())?;
    let mut lines = text.split("\r\n");
    if lines.next() != Some("GET / HTTP/1.1") {
        return Err(());
    }
    let fields: Vec<_> = lines
        .map(|l| l.split_once(':').map(|(name, value)| (name, value.trim())))
        .collect::<Option<_>>()
        .ok_or(())?;
    // Une ligne en double est refusée : laquelle croire ?
    let one = |wanted: &str| {
        let mut all = fields
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(wanted));
        match (all.next(), all.next()) {
            (Some((_, value)), None) => Ok(*value),
            _ => Err(()),
        }
    };
    let lists = |value: &str, word: &str| {
        value
            .split(',')
            .any(|w| w.trim().eq_ignore_ascii_case(word))
    };
    // `Host` : une page qui détourne son propre nom de domaine garde ce nom ici.
    let ours = ["127.0.0.1:5761", "localhost:5761"].contains(&one("Host")?);
    let key = one("Sec-WebSocket-Key")?;
    if one("Origin")? != ORIGIN
        || !ours
        || !lists(one("Upgrade")?, "websocket")
        || !lists(one("Connection")?, "upgrade")
        || one("Sec-WebSocket-Version")? != "13"
        || !lists(one("Sec-WebSocket-Protocol")?, "binary")
        || key.len() != 24
    {
        return Err(());
    }
    let proof = base64(&sha1(
        format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
    ));
    let answer = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {proof}\r\nSec-WebSocket-Protocol: binary\r\n\r\n"
    );
    Ok(Some((answer.into_bytes(), end + 4)))
}

/// Octets pour le navigateur, en un message.
pub fn frame(bytes: &[u8]) -> Vec<u8> {
    message(0x82, bytes)
}

/// Betaflight est parti : le site le voit tout de suite.
pub fn goodbye() -> Vec<u8> {
    message(0x88, &1001u16.to_be_bytes())
}

fn message(kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut all = vec![kind];
    match bytes.len() {
        n @ 0..126 => all.push(n as u8),
        n => {
            all.push(126);
            all.extend(u16::try_from(n).expect("4 Kio au plus").to_be_bytes());
        }
    }
    all.extend(bytes);
    all
}

/// Messages du navigateur, reçus en morceaux quelconques.
#[derive(Default)]
pub struct Frames(Vec<u8>);

impl Frames {
    /// Ajoute `bytes`. Les octets pour Betaflight vont dans `inside`, les réponses au navigateur dans
    /// `back`. `false` : liaison à fermer.
    pub fn take(&mut self, bytes: &[u8], inside: &mut Vec<u8>, back: &mut Vec<u8>) -> bool {
        self.0.extend(bytes);
        loop {
            let Some((&[head, size], rest)) = self.0.split_first_chunk::<2>() else {
                return true;
            };
            let (length, rest) = match size & 0x7f {
                126 => match rest.split_first_chunk() {
                    Some((n, rest)) => (usize::from(u16::from_be_bytes(*n)), rest),
                    None => return true,
                },
                127 => match rest.split_first_chunk() {
                    Some((n, rest)) => (
                        usize::try_from(u64::from_be_bytes(*n)).unwrap_or(usize::MAX),
                        rest,
                    ),
                    None => return true,
                },
                n => (usize::from(n), rest),
            };
            // Un navigateur masque toujours, et aucune extension n'a été acceptée.
            if size & 0x80 == 0 || head & 0x70 != 0 || length > LONGEST_FRAME {
                return false;
            }
            let Some((mask, rest)) = rest.split_first_chunk::<4>() else {
                return true;
            };
            let Some(hidden) = rest.get(..length) else {
                return true;
            };
            let plain = hidden.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m);
            match head & 0x0f {
                // Suite, texte et octets : Betaflight ne connaît pas de messages.
                0..=2 => inside.extend(plain),
                8 => {
                    back.extend(message(0x88, &[]));
                    return false;
                }
                9 if length < 126 => back.extend(message(0x8a, &plain.collect::<Vec<_>>())),
                10 => {}
                _ => return false,
            }
            let used = self.0.len() - rest.len() + length;
            self.0.drain(..used);
        }
    }
}

/// Demandé par le protocole pour prouver qu'on le parle ; ne protège rien.
fn sha1(bytes: &[u8]) -> [u8; 20] {
    let mut h = [
        0x6745_2301u32,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let mut all = bytes.to_vec();
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend((bytes.len() as u64 * 8).to_be_bytes());
    for block in all.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (w, b) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *w = u32::from_be_bytes(*b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5a82_7999u32),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = [a.rotate_left(5), f, e, k, w]
                .into_iter()
                .fold(0, u32::wrapping_add);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    for (o, h) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *o = h.to_be_bytes();
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            if i <= three.len() {
                out.push(LETTERS[(bits >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Demande de Chrome 159 depuis le site officiel, relevée le 29/12/2026.
    const REAL: &str = "GET / HTTP/1.1\r\nHost: 127.0.0.1:5761\r\nConnection: Upgrade\r\n\
        Pragma: no-cache\r\nUpgrade: websocket\r\nOrigin: https://app.betaflight.com\r\n\
        Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
        Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n\
        Sec-WebSocket-Protocol: binary\r\n\r\n";

    #[test]
    fn the_official_site_is_welcomed() {
        // Clé et réponse données en exemple par la RFC 6455, 1.3.
        let (answer, used) = welcome(REAL.as_bytes()).unwrap().unwrap();
        let answer = String::from_utf8(answer).unwrap();
        assert!(answer.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"));
        assert!(!answer.contains("deflate"));
        assert_eq!(used, REAL.len());
        assert_eq!(welcome(&REAL.as_bytes()[..90]), Ok(None));
        // Les exemples publiés du SHA-1, dont un bloc plein.
        assert_eq!(sha1(b"abc")[..4], [0xa9, 0x99, 0x3e, 0x36]);
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha1(long)[..4], [0x84, 0x98, 0x3e, 0x44]);
    }

    #[test]
    fn every_other_page_is_refused() {
        let site = "Origin: https://app.betaflight.com";
        for (from, to) in [
            (site, "Origin: https://exemple.com"),
            (site, "Origin: http://app.betaflight.com"),
            (site, "Origin: https://app.betaflight.com.exemple.com"),
            (site, "Origin: null"),
            (site, "X: y"),
            (
                site,
                "Origin: https://exemple.com\r\nOrigin: https://app.betaflight.com",
            ),
            ("Host: 127.0.0.1:5761", "Host: exemple.com:5761"),
            ("Upgrade: websocket", "Upgrade: h2c"),
            ("Version: 13", "Version: 8"),
            ("Protocol: binary", "Protocol: autre"),
            ("GET /", "POST /"),
        ] {
            let other = REAL.replacen(from, to, 1);
            assert_ne!(other, REAL, "{to}");
            assert_eq!(welcome(other.as_bytes()), Err(()), "{to}");
        }
        assert_eq!(welcome(&[b'a'; LONGEST_REQUEST]), Err(()));
    }

    fn masked(kind: u8, bytes: &[u8]) -> Vec<u8> {
        let mut all = message(kind, bytes);
        all[1] |= 0x80;
        let start = all.len() - bytes.len();
        let mask = [1, 2, 3, 4];
        all.splice(start.., mask);
        all.extend(bytes.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        all
    }

    #[test]
    fn messages_survive_any_cut() {
        let long = vec![7; 300];
        let sent = [
            masked(0x82, b"$M<"),
            masked(0x89, b"la"),
            masked(0x82, &long),
        ]
        .concat();
        for cut in 1..sent.len() {
            let (mut frames, mut inside, mut back) = (Frames::default(), vec![], vec![]);
            for part in sent.chunks(cut) {
                assert!(frames.take(part, &mut inside, &mut back));
            }
            assert_eq!(inside, [b"$M<", &long[..]].concat(), "coupé tous les {cut}");
            assert_eq!(back, message(0x8a, b"la"));
        }
    }

    #[test]
    fn a_message_that_breaks_the_rules_ends_the_link() {
        let take = |sent: &[u8]| {
            let (mut inside, mut back) = (vec![], vec![]);
            let goes_on = Frames::default().take(sent, &mut inside, &mut back);
            (goes_on, inside, back)
        };
        let ended = |back: Vec<u8>| (false, vec![], back);
        assert_eq!(take(&masked(0x88, b"")), ended(message(0x88, &[])));
        assert_eq!(take(&frame(b"$M<")), ended(vec![]), "sans masque");
        assert_eq!(take(&masked(0xc2, b"$M<")), ended(vec![]), "compressé");
        let huge = [&[0x82, 0xff][..], &u64::MAX.to_be_bytes()].concat();
        assert_eq!(take(&huge), ended(vec![]), "trop long");
    }
}
