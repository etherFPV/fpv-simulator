//! Manette virtuelle pour les essais du jeu : mêmes axes et boutons qu'une DualSense sous Linux.
//!
//! `manette ORDRES` suit un fichier où chaque ligne est `axe CODE VALEUR` ou `bouton CODE 0|1`,
//! ou `branchee 0|1` : débranchée, puis rebranchée au repos.
//! S'arrête quand le fichier disparaît. Demande `/dev/uinput`.

use evdev::uinput::VirtualDevice;
use evdev::{AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, InputEvent, InputId, KeyCode};
use evdev::{EventType, UinputAbsSetup};
use std::io::{BufRead, BufReader};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("fichier d'ordres attendu")?;
    let mut orders = BufReader::new(std::fs::File::open(&path)?);
    let mut device = Some(plug()?);
    println!("prête");
    let mut line = String::new();
    while std::fs::exists(&path)? {
        if orders.read_line(&mut line)? == 0 || !line.ends_with('\n') {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        let mut words = line.split_whitespace();
        let kind = match words.next() {
            Some("axe") => EventType::ABSOLUTE,
            Some("bouton") => EventType::KEY,
            Some("branchee") => {
                // L'ancienne disparaît avant que la nouvelle n'arrive.
                drop(device.take());
                if words.next() == Some("1") {
                    device = Some(plug()?);
                }
                line.clear();
                continue;
            }
            _ => return Err(format!("ordre inconnu : {line}").into()),
        };
        let mut number = || words.next().unwrap_or_default().parse::<i32>();
        let (code, value) = (number()?, number()?);
        let pad = device.as_mut().ok_or("manette débranchée")?;
        pad.emit(&[InputEvent::new(kind.0, code.try_into()?, value)])?;
        line.clear();
    }
    Ok(())
}

fn plug() -> Result<VirtualDevice, Box<dyn std::error::Error>> {
    // Sans BTN_C ni BTN_Z, comme la vraie : SDL désigne les boutons par leur rang.
    let codes = (0x130..=0x13e).filter(|c| ![0x132, 0x135].contains(c));
    let keys: AttributeSet<KeyCode> = codes.map(KeyCode::new).collect();
    let mut builder = VirtualDevice::builder()?
        .name("DualSense virtuelle")
        .input_id(InputId::new(BusType::BUS_USB, 0x054c, 0x0ce6, 0x8111))
        .with_keys(&keys)?;
    for code in [0, 1, 2, 3, 4, 5, 16, 17] {
        let (rest, min, max) = match code {
            2 | 5 => (0, 0, 255),
            16 | 17 => (0, -1, 1),
            _ => (128, 0, 255),
        };
        let info = AbsInfo::new(rest, min, max, 0, 0, 0);
        builder = builder.with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode(code), info))?;
    }
    Ok(builder.build()?)
}
