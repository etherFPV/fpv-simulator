//! Dialogue avec un appareil ouvert. Seul endroit qui parle à evdev.

use crate::device::AxisInfo;
use crate::raw::RawState;
use evdev::raw_stream::RawDevice;
use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub struct Link {
    device: RawDevice,
}

impl Link {
    /// Ouvre en lecture seule et sans attente : une lecture ne peut pas bloquer le thread.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        let device = RawDevice::from_fd(OwnedFd::from(file))?;
        Ok(Self { device })
    }

    pub fn axes(&self) -> io::Result<Vec<AxisInfo>> {
        let axes = self.device.get_absinfo()?;
        Ok(axes
            .map(|(code, info)| AxisInfo {
                code: code.0,
                min: info.minimum(),
                max: info.maximum(),
            })
            .collect())
    }

    /// Réserve l'appareil. La réservation tombe à la fermeture.
    pub fn grab(&mut self) -> bool {
        self.device.grab().is_ok()
    }

    /// Met à 0 le filtre `fuzz` de chaque axe. Vrai si plus aucun axe n'est filtré.
    pub fn clear_fuzz(&self) -> bool {
        let Ok(axes) = self.device.get_abs_state() else {
            return false;
        };
        (0..)
            .zip(axes)
            .filter(|(_, info)| info.fuzz != 0)
            .all(|(code, mut info)| {
                info.fuzz = 0;
                let request = libc::_IOW::<libc::input_absinfo>(u32::from(b'E'), 0xc0 + code);
                // SAFETY: EVIOCSABS lit une seule `input_absinfo`, valide pendant l'appel, sur un
                // descripteur ouvert. `code` reste sous 64, la taille du tableau.
                unsafe { libc::ioctl(self.device.as_raw_fd(), request, &raw const info) == 0 }
            })
    }

    /// Relit l'état complet dans le noyau.
    pub fn read_state(&self) -> io::Result<RawState> {
        let mut raw = RawState::default();
        for (code, info) in (0..).zip(self.device.get_abs_state()?) {
            raw.set_axis(code, info.value);
        }
        for key in self.device.get_key_state()?.iter() {
            raw.set_button(key.0, true);
        }
        Ok(raw)
    }

    /// Attend des événements au plus `timeout_ms`. Vrai s'il y a quelque chose à lire.
    pub fn wait(&self, timeout_ms: i32) -> io::Result<bool> {
        let mut fd = libc::pollfd {
            fd: self.device.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: un seul `pollfd`, valide pendant l'appel.
        let count = unsafe { libc::poll(&raw mut fd, 1, timeout_ms) };
        if count < 0 {
            let error = io::Error::last_os_error();
            return match error.kind() {
                io::ErrorKind::Interrupted => Ok(false),
                _ => Err(error),
            };
        }
        if fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(io::ErrorKind::NotConnected.into());
        }
        Ok(count > 0)
    }

    /// Transmet les événements en attente : genre, code, valeur.
    pub fn drain(&mut self, mut each: impl FnMut(u16, u16, i32)) -> io::Result<()> {
        match self.device.fetch_events() {
            Ok(events) => {
                events.for_each(|e| each(e.event_type().0, e.code(), e.value()));
                Ok(())
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(())
            }
            Err(e) => Err(e),
        }
    }
}
