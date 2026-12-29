//! Client MSP v2 du jeu. Bloquant : jamais depuis le thread de simulation.
use crate::space::Link;
use crate::status::{
    Attitude, FcStatus, ModeRange, parse_attitude, parse_mode_ranges, parse_status,
};
use crate::{MspError, Network};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Port de Betaflight Configurator (UART1).
pub const CONFIGURATOR_PORT: u16 = 5761;
/// Port réservé au jeu (UART2).
pub const GAME_PORT: u16 = 5762;

const MSP_MODE_RANGES: u16 = 34;
const MSP_FEATURE_CONFIG: u16 = 36;
const MSP_MIXER_CONFIG: u16 = 42;
const MSP_REBOOT: u16 = 68;
const MSP_ATTITUDE: u16 = 108;
const MSP_BOXIDS: u16 = 119;
const MSP_STATUS_EX: u16 = 150;
const MSP2_CLI_SETTING: u16 = 0x3010;
const MSP2_CLI_COMMAND: u16 = 0x3012;

const HEADER: usize = 8;
/// Essais d'une commande dont la réponse arrive abîmée ou incomplète.
const TRIES: usize = 3;
/// Bien plus que la plus longue réponse de Betaflight.
const MAX_PAYLOAD: usize = 8192;

#[derive(Debug, PartialEq)]
struct Frame {
    cmd: u16,
    refused: bool,
    payload: Vec<u8>,
}

/// CRC-8/DVB-S2.
fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, b| {
        (0..8).fold(crc ^ b, |c, _| {
            (c << 1) ^ if c & 0x80 != 0 { 0xD5 } else { 0 }
        })
    })
}

fn encode(cmd: u16, payload: &[u8]) -> Vec<u8> {
    let len = u16::try_from(payload.len()).expect("requête courte");
    let mut out = b"$X<\0".to_vec();
    out.extend(cmd.to_le_bytes());
    out.extend(len.to_le_bytes());
    out.extend(payload);
    out.push(crc8(&out[3..]));
    out
}

/// Première trame complète de `buf`, qu'elle retire. `None` : il manque des octets.
fn take_frame(buf: &mut Vec<u8>) -> Result<Option<Frame>, MspError> {
    let start =
        (0..buf.len()).find(|&i| buf[i] == b'$' && buf.get(i + 1).is_none_or(|b| *b == b'X'));
    buf.drain(..start.unwrap_or(buf.len()));
    if buf.len() < HEADER {
        return Ok(None);
    }
    if !matches!(buf[2], b'>' | b'!') {
        return Err(MspError::BadFrame("sens inattendu"));
    }
    let len = usize::from(u16::from_le_bytes([buf[6], buf[7]]));
    if len > MAX_PAYLOAD {
        return Err(MspError::BadFrame("longueur impossible"));
    }
    let end = HEADER + len;
    if buf.len() <= end {
        return Ok(None);
    }
    if crc8(&buf[3..end]) != buf[end] {
        return Err(MspError::BadFrame("somme de contrôle fausse"));
    }
    let frame = Frame {
        cmd: u16::from_le_bytes([buf[4], buf[5]]),
        refused: buf[2] == b'!',
        payload: buf[HEADER..end].to_vec(),
    };
    buf.drain(..=end);
    Ok(Some(frame))
}

/// Connexion au port MSP du jeu. Toute erreur ferme la liaison ; la demande suivante la rouvre.
///
/// Pendant une pause, Betaflight ne répond plus : suspendre les demandes.
pub struct MspClient {
    network: Network,
    port: u16,
    timeout: Duration,
    stream: Option<Link>,
    buf: Vec<u8>,
    box_ids: Vec<u8>,
}

impl MspClient {
    /// `timeout` borne chaque échange. Betaflight répond en 10 à 20 ms.
    pub fn connect(port: u16, timeout: Duration) -> Result<Self, MspError> {
        Self::connect_in(&Network::Shared, port, timeout)
    }

    /// `network` : celui de Betaflight.
    pub fn connect_in(network: &Network, port: u16, timeout: Duration) -> Result<Self, MspError> {
        let mut client = Self {
            network: network.clone(),
            port,
            timeout,
            stream: None,
            buf: Vec::new(),
            box_ids: Vec::new(),
        };
        client.open()?;
        Ok(client)
    }

    fn open(&mut self) -> Result<&TcpStream, MspError> {
        if self.stream.is_none() {
            let stream = self.network.connect(self.port, self.timeout)?;
            stream.set_nodelay(true)?;
            stream.set_write_timeout(Some(self.timeout))?;
            self.buf.clear();
            // Betaflight a pu redémarrer avec d'autres modes.
            self.box_ids.clear();
            self.stream = Some(stream);
        }
        self.stream.as_deref().ok_or(MspError::Timeout)
    }

    fn request(&mut self, cmd: u16, payload: &[u8]) -> Result<Vec<u8>, MspError> {
        self.request_for(cmd, payload, |_| true)
    }

    /// `ours` : cette réponse est à cette demande. Après un silence, Betaflight répond d'abord aux
    /// demandes abandonnées, même sur une connexion neuve : sans ce tri, tout resterait décalé.
    fn request_for(
        &mut self,
        cmd: u16,
        payload: &[u8],
        ours: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, MspError> {
        let result = self.exchange(cmd, payload, ours);
        if !matches!(result, Ok(_) | Err(MspError::Refused(_))) {
            self.stream = None;
        }
        result
    }

    fn exchange(
        &mut self,
        cmd: u16,
        payload: &[u8],
        ours: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>, MspError> {
        let deadline = Instant::now() + self.timeout;
        self.open()?.write_all(&encode(cmd, payload))?;
        let mut chunk = [0; 1024];
        loop {
            while let Some(frame) = take_frame(&mut self.buf)? {
                // Une réponse à une demande abandonnée peut encore arriver.
                if frame.cmd != cmd || !(frame.refused || ours(&frame.payload)) {
                    continue;
                }
                return if frame.refused {
                    Err(MspError::Refused(cmd))
                } else {
                    Ok(frame.payload)
                };
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(MspError::Timeout);
            }
            let mut stream = self.open()?;
            stream.set_read_timeout(Some(left))?;
            match stream.read(&mut chunk) {
                Ok(0) => return Err(std::io::Error::from(ErrorKind::ConnectionReset).into()),
                Ok(n) => self.buf.extend(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Err(MspError::Timeout);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Modes actifs, armement et ce qui l'empêche.
    pub fn status(&mut self) -> Result<FcStatus, MspError> {
        if self.box_ids.is_empty() {
            let mut ids = Vec::new();
            for page in 0..8 {
                let part = self.request(MSP_BOXIDS, &[page])?;
                ids.extend(&part);
                if part.len() < 32 {
                    break;
                }
            }
            self.box_ids = ids;
        }
        let payload = self.request(MSP_STATUS_EX, &[])?;
        parse_status(&payload, &self.box_ids)
    }

    pub fn attitude(&mut self) -> Result<Attitude, MspError> {
        parse_attitude(&self.request(MSP_ATTITUDE, &[])?)
    }

    /// Plages de voies qui activent les modes, dont l'armement.
    pub fn mode_ranges(&mut self) -> Result<Vec<ModeRange>, MspError> {
        parse_mode_ranges(&self.request(MSP_MODE_RANGES, &[])?)
    }

    pub(crate) fn features(&mut self) -> Result<u32, MspError> {
        let payload = self.request(MSP_FEATURE_CONFIG, &[])?;
        let bytes = payload
            .first_chunk()
            .ok_or(MspError::BadFrame("réponse trop courte"))?;
        Ok(u32::from_le_bytes(*bytes))
    }

    /// Type de châssis et inversion du lacet.
    pub(crate) fn mixer(&mut self) -> Result<[u8; 2], MspError> {
        let payload = self.request(MSP_MIXER_CONFIG, &[])?;
        payload
            .first_chunk()
            .copied()
            .ok_or(MspError::BadFrame("réponse trop courte"))
    }

    /// Valeur d'un réglage de la ligne de commande de Betaflight.
    pub fn setting(&mut self, name: &str) -> Result<String, MspError> {
        self.setting_exchange(name, name)
    }

    /// Change un réglage en mémoire et rend la valeur retenue. Perdu sans [`Self::save`].
    pub fn set_setting(&mut self, name: &str, value: &str) -> Result<String, MspError> {
        self.setting_exchange(name, &format!("{name} = {value}"))
    }

    /// Refait un échange perdu. Le thread réseau de Betaflight SITL vide son tampon d'envoi
    /// pendant qu'il se remplit, sans verrou : une longue réponse perd parfois des octets.
    /// Seulement pour des demandes qu'on peut répéter sans changer le résultat.
    fn retry<T>(
        &mut self,
        mut exchange: impl FnMut(&mut Self) -> Result<T, MspError>,
    ) -> Result<T, MspError> {
        for _ in 1..TRIES {
            match exchange(self) {
                Err(MspError::BadFrame(_) | MspError::Timeout) => {}
                result => return result,
            }
        }
        exchange(self)
    }

    fn setting_exchange(&mut self, name: &str, request: &str) -> Result<String, MspError> {
        self.retry(|c| c.setting_once(name, request))
    }

    fn setting_once(&mut self, name: &str, request: &str) -> Result<String, MspError> {
        let value = |payload: &[u8]| {
            let text = String::from_utf8_lossy(payload);
            let (n, value) = text.trim_end_matches('\0').split_once('=')?;
            (n.trim() == name).then(|| value.trim().to_owned())
        };
        let ours = |payload: &[u8]| value(payload).is_some();
        let payload = self.request_for(MSP2_CLI_SETTING, request.as_bytes(), ours)?;
        value(&payload).ok_or(MspError::BadFrame("autre réglage que celui demandé"))
    }

    /// Exécute une ligne de commande de Betaflight et rend son texte. Refusé si l'onglet CLI de
    /// Configurator est ouvert. Une réponse perdue fait répéter la commande.
    pub fn cli(&mut self, line: &str) -> Result<String, MspError> {
        self.retry(|c| c.cli_once(line))
    }

    fn cli_once(&mut self, line: &str) -> Result<String, MspError> {
        let mut text = Vec::new();
        loop {
            let mut request = line.as_bytes().to_vec();
            if !text.is_empty() {
                let offset = u16::try_from(text.len()).map_err(|_| MspError::Truncated)?;
                request.push(0);
                request.extend(offset.to_le_bytes());
            }
            let payload = self.request(MSP2_CLI_COMMAND, &request)?;
            let Some(([low, high, flags], part)) = payload.split_first_chunk() else {
                return Err(MspError::BadFrame("réponse trop courte"));
            };
            if flags & 2 != 0 {
                return Err(MspError::Refused(MSP2_CLI_COMMAND));
            }
            if flags & 1 != 0 {
                return Err(MspError::Truncated);
            }
            text.extend(part);
            if text.len() >= usize::from(u16::from_le_bytes([*low, *high])) {
                return Ok(String::from_utf8_lossy(&text).into_owned());
            }
            if part.is_empty() {
                return Err(MspError::BadFrame("texte incomplet"));
            }
        }
    }

    /// Pourquoi Betaflight a remis ses réglages à zéro la dernière fois. `EMPTY` : jamais depuis
    /// leur création.
    pub fn last_reset(&mut self) -> Result<String, MspError> {
        let status = self.cli("status")?;
        let (_, after) = status
            .split_once("last reset:")
            .ok_or(MspError::BadFrame("dernière remise à zéro absente"))?;
        Ok(after.lines().next().unwrap_or("").trim().to_owned())
    }

    /// Enregistre les réglages. Refusé drone armé.
    pub fn save(&mut self) -> Result<(), MspError> {
        self.cli("save").map(drop)
    }

    /// Redémarre Betaflight : il s'arrête avec le code 0, à relancer. Refusé drone armé.
    pub fn reboot(&mut self) -> Result<(), MspError> {
        self.request(MSP_REBOOT, &[0]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn reply(cmd: u16, payload: &[u8]) -> Vec<u8> {
        let mut b = encode(cmd, payload);
        b[2] = b'>';
        b
    }

    /// Valeur de contrôle publiée du CRC-8/DVB-S2.
    #[test]
    fn crc_check_value() {
        assert_eq!(crc8(b"123456789"), 0xBC);
    }

    #[test]
    fn request_bytes() {
        let b = encode(0x3010, b"ab");
        assert_eq!(b[..10], *b"$X<\0\x10\x30\x02\0ab");
        assert_eq!(b[10], crc8(&b[3..10]));
        assert_eq!(b.len(), 11);
    }

    #[test]
    fn frames_arrive_in_pieces_after_noise() {
        let mut stream = b"bruit$".to_vec();
        stream.extend(reply(108, &[1, 2, 3]));
        stream.extend(reply(101, &[]));
        let mut buf = Vec::new();
        let mut got = Vec::new();
        for byte in stream {
            buf.push(byte);
            while let Some(f) = take_frame(&mut buf).unwrap() {
                got.push((f.cmd, f.payload));
            }
        }
        assert_eq!(got, [(108, vec![1, 2, 3]), (101, vec![])]);
    }

    #[test]
    fn damaged_frames_are_refused() {
        let good = reply(108, &[1, 2, 3]);
        for i in 3..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x10;
            // Une longueur agrandie fait attendre la suite, puis le CRC tranche.
            bad.resize(MAX_PAYLOAD + 64, 0);
            assert!(take_frame(&mut bad).is_err(), "octet {i}");
        }
        let mut huge = b"$X>\0\x6c\0\xff\xff".to_vec();
        assert!(take_frame(&mut huge).is_err());
    }

    #[test]
    fn error_reply_is_reported() {
        let mut b = reply(7, &[]);
        b[2] = b'!';
        assert!(take_frame(&mut b).unwrap().unwrap().refused);
    }

    /// Un faux Betaflight : muet, puis qui abîme sa réponse, puis normal.
    #[test]
    fn silence_and_damage_end_in_time_then_the_link_recovers() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let fake = std::thread::spawn(move || {
            let good = reply(MSP_ATTITUDE, &[0, 0, 0, 0, 90, 0]);
            let mut bad = good.clone();
            bad[9] ^= 1;
            for answer in [vec![], bad, good] {
                let (mut client, _) = server.accept().unwrap();
                let mut request = [0; 9];
                client.read_exact(&mut request).unwrap();
                client.write_all(&answer).unwrap();
                // Attend que le client ferme.
                let _ = client.read(&mut request);
            }
        });
        let mut msp = MspClient::connect(port, Duration::from_millis(100)).unwrap();
        let start = Instant::now();
        assert!(matches!(msp.attitude(), Err(MspError::Timeout)));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(matches!(msp.attitude(), Err(MspError::BadFrame(_))));
        assert_eq!(msp.attitude().unwrap().heading_deg, 90.0);
        drop(msp);
        fake.join().unwrap();
    }

    /// Après un silence, les réponses aux demandes abandonnées arrivent d'abord.
    #[test]
    fn late_answers_never_shift_the_next_ones() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let fake = std::thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let mut answers = vec!["vieux = 1"; 5];
            answers.push("neuf = 2");
            while let Ok(1..) = client.read(&mut [0; 64]) {
                for a in answers.drain(..) {
                    let _ = client.write_all(&reply(MSP2_CLI_SETTING, a.as_bytes()));
                }
            }
        });
        let mut msp = MspClient::connect(port, Duration::from_millis(100)).unwrap();
        assert_eq!(msp.setting("neuf").unwrap(), "2");
        drop(msp);
        fake.join().unwrap();
    }

    /// Betaflight SITL perd parfois des octets d'une longue réponse : la commande est refaite.
    #[test]
    fn a_damaged_answer_to_a_command_is_asked_again_from_the_start() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let fake = std::thread::spawn(move || {
            let page = |text: &[u8]| {
                let mut payload = vec![6, 0, 0];
                payload.extend(text);
                reply(MSP2_CLI_COMMAND, &payload)
            };
            let mut requests = Vec::new();
            let mut cut = page(b"def");
            cut.remove(9);
            for answers in [vec![page(b"abc"), cut], vec![page(b"abc"), page(b"def")]] {
                let (mut client, _) = server.accept().unwrap();
                for a in answers {
                    let mut request = [0; 64];
                    let n = client.read(&mut request).unwrap();
                    requests.push(n);
                    client.write_all(&a).unwrap();
                }
                let _ = client.read(&mut [0; 9]);
            }
            requests
        });
        let mut msp = MspClient::connect(port, Duration::from_millis(100)).unwrap();
        assert_eq!(msp.cli("diff").unwrap(), "abcdef");
        drop(msp);
        // Première page, suite, puis tout depuis le début.
        assert_eq!(fake.join().unwrap(), [13, 16, 13, 16]);
    }
}
